//! The world of the port in the tests of `common/msg.c`: a `MsgHost` that
//! writes the trace which `shim/static_msg.c` writes for the C, line by line,
//! and the same dump of the whole state.

use std::io::Write as _;

use rmpv_common::host::MsgHost;
use rmpv_common::msg::{
    self as port, MP_GLOBAL_LOG, MSGL_FATAL, MpFile, MpLog, MpLogBuffer, MpLogBufferEntry,
    MpLogBufferState, MpLogOwner, MpLogRoot, NO_FILE, WakeupCb,
};
use rmpv_misc::cprintf::{CArg, vsnprintf};

/// What the calls outside answer, in the order of `dt_msg_world`.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Answers {
    pub(super) tty: [bool; 2],
    pub(super) background: bool,
    pub(super) size: (i32, i32),
    pub(super) fopen_fails: bool,
    pub(super) create_result: i32,
    pub(super) no_path: bool,
}

/// One thread's view of a root, and all the memory behind it. A state that
/// is handed out is `None` here, so a second lock fails the test.
#[derive(Debug)]
pub(super) struct World {
    pub(super) trace: Vec<u8>,
    pub(super) answers: Answers,
    pub(super) script: std::vec::IntoIter<u8>,
    root: Option<MpLogRoot>,
    active: Option<bool>,
    buffers: Vec<Option<MpLogBufferState>>,
    root_counter: u64,
    /// The level and the counter of each log.
    logs: Vec<(i32, u64)>,
    log_file: MpFile,
    thread: Option<(MpLogBuffer, MpFile)>,
    files: u64,
    sec: f64,
    ns: i64,
}

fn show(s: Option<&[u8]>) -> String {
    s.map_or_else(
        || "(null)".to_owned(),
        |s| s.iter().map(|&b| char::from(b)).collect(),
    )
}

impl World {
    pub(super) fn new() -> Self {
        Self {
            trace: Vec::new(),
            answers: Answers::default(),
            script: Vec::new().into_iter(),
            root: None,
            active: None,
            buffers: Vec::new(),
            root_counter: 0,
            logs: vec![(0, 0); 2],
            log_file: NO_FILE,
            thread: None,
            files: 0,
            sec: 0.0,
            ns: 0,
        }
    }

    /// Adds `text` to the trace, each `char` as the byte of its number.
    pub(super) fn say(&mut self, text: &str) {
        self.trace.extend(text.chars().map(|c| c as u8));
    }

    fn say_bstr(&mut self, name: &str, s: &[u8]) {
        write!(self.trace, "{name} {} ", s.len()).unwrap();
        self.trace.extend(s);
        self.trace.push(b'\n');
    }

    /// `give` of the shim.
    pub(super) fn give(&mut self, s: &[u8]) {
        self.say_bstr("result", s);
    }

    pub(super) const fn root(&mut self) -> &mut MpLogRoot {
        self.root.as_mut().unwrap()
    }

    pub(super) fn buffer(&mut self, id: MpLogBuffer) -> &mut MpLogBufferState {
        self.buffers[id.id as usize - 1].as_mut().unwrap()
    }

    /// Adds a log that `mp_log_new` made: its number, which is that of the
    /// shim.
    pub(super) fn add_log(&mut self, log: port::MpLogFields) -> MpLog {
        if !log.has_root {
            return port::MP_NULL_LOG;
        }
        let logs = &mut self.root().logs;
        logs.push(log);
        let id = logs.len() as u64 - 1;
        self.logs.push((0, 0));
        MpLog { id }
    }

    pub(super) fn say_entry(&mut self, e: &MpLogBufferEntry) {
        write!(self.trace, "entry {} ", e.level).unwrap();
        self.trace.extend(&e.prefix);
        self.trace.push(b' ');
        self.trace.extend(&e.text);
        self.trace.push(b'\n');
    }

    fn say_log(&mut self, n: usize, log: &port::MpLogFields) {
        let (level, counter) = self.logs[n];
        self.say(&format!(
            "log {n} prefix {} verbose {} max {} terminal {} level {level} counter {counter}\n",
            show(log.prefix.as_deref()),
            show(Some(&log.verbose_prefix)),
            log.max_level,
            log.terminal_level,
        ));
        for partial in log.partial.iter().filter(|p| !p.is_empty()) {
            self.say_bstr("partial", partial);
        }
    }

    fn say_buffer(&mut self, b: port::MpLogBufferRef) {
        let (cb, id) = match b.wakeup_cb {
            WakeupCb::Unset => ("none", 0),
            WakeupCb::LogFile => ("file", 0),
            WakeupCb::Client(id) => ("client", id),
        };
        let s = self.buffer_take(b.buffer);
        self.say(&format!(
            "buffer {} level {} cb {cb} {id} capacity {} entry0 {} num {} dropped {} silent {}\n",
            b.buffer.id,
            b.level,
            s.capacity,
            s.entry0,
            s.num_entries,
            s.dropped,
            i32::from(s.silent),
        ));
        for n in 0..s.num_entries {
            let slot = &s.entries[((s.entry0 + n) % s.capacity) as usize];
            self.say_entry(slot.as_ref().unwrap());
        }
        self.buffers[b.buffer.id as usize - 1] = Some(s);
    }

    /// `dt_msg_state` of the shim.
    pub(super) fn say_state(&mut self, owner: &MpLogOwner) {
        let number = |b: Option<MpLogBuffer>| b.map_or(0, |b| b.id);
        let r = self.root.clone().unwrap();
        for level in &r.msg_levels {
            self.say(&format!("msg_level {}\n", show(Some(level))));
        }
        let b = i32::from;
        self.say(&format!(
            "term {} module {} time {} blank {} status {} color {} {} tty {} {}\n",
            b(r.use_terminal),
            b(r.module),
            b(r.show_time),
            r.blank_lines,
            r.status_lines,
            b(r.color[1]),
            b(r.color[2]),
            b(r.isatty[1]),
            b(r.isatty[2]),
        ));
        self.say(&format!(
            "verbose {} quiet {} stderr {} early {} {} stats {} log {} active {} indent {} counter {}\n",
            r.verbose,
            b(r.really_quiet),
            b(r.force_stderr),
            number(r.early_buffer),
            number(r.early_filebuffer),
            r.stats_file.id,
            self.log_file.id,
            b(self.active.unwrap()),
            r.module_indent,
            self.root_counter,
        ));
        self.say(&format!(
            "log_path {} stats_path {} file buffer {}\n",
            show(owner.log_path.as_deref()),
            show(owner.stats_path.as_deref()),
            number(owner.log_file_buffer),
        ));
        self.say_bstr("buffer", &r.buffer);
        self.say_bstr("term_msg", &r.term_msg);
        self.say_bstr("term_msg_tmp", &r.term_msg_tmp);
        self.say_bstr("status_line", &r.status_line);
        self.say_bstr("term_status_msg", &r.term_status_msg);
        if r.status_log.id != 0 {
            self.say(&format!("status_log {}\n", r.status_log.id));
        }
        for (n, log) in r.logs.iter().enumerate().skip(1) {
            self.say_log(n, log);
        }
        for buffer in &r.buffers {
            self.say_buffer(*buffer);
        }
    }
}

impl MsgHost for World {
    fn root_lock_init(&mut self, root: MpLogRoot) {
        self.say("init root\n");
        self.root = Some(root);
    }

    fn root_lock(&mut self) -> MpLogRoot {
        self.say("lock root\n");
        self.root.take().unwrap()
    }

    fn root_unlock(&mut self, root: MpLogRoot) {
        self.say("unlock root\n");
        assert!(self.root.replace(root).is_none());
    }

    fn root_take(&mut self) -> MpLogRoot {
        self.root.take().unwrap()
    }

    fn root_put(&mut self, root: MpLogRoot) {
        assert!(self.root.replace(root).is_none());
    }

    fn root_lock_destroy(&mut self, _root: MpLogRoot) {
        self.say("destroy root\n");
    }

    fn log_file_lock_init(&mut self, active: bool) {
        self.say("init file\n");
        self.active = Some(active);
    }

    fn log_file_lock(&mut self) -> bool {
        self.say("lock file\n");
        self.active.take().unwrap()
    }

    fn log_file_unlock(&mut self, active: bool) {
        self.say("unlock file\n");
        assert!(self.active.replace(active).is_none());
    }

    fn set_log_file_thread_active(&mut self, active: bool) {
        assert!(self.active.replace(active).is_some());
    }

    fn log_file_lock_destroy(&mut self) {
        self.say("destroy file\n");
    }

    fn log_file_wakeup_init(&mut self) {
        self.say("init cond\n");
    }

    /// `dt_cond_wait` of the shim.
    fn log_file_wakeup_wait(&mut self, active: bool) -> bool {
        assert!(self.active.replace(active).is_none());
        let action = self.script.next().unwrap_or(b's');
        self.say(&format!("wait {}\n", char::from(action)));
        match action {
            b'd' => {
                let (buffer, _) = self.thread.unwrap();
                let _ = port::mp_msg_log_buffer_read(self, buffer);
            }
            b'm' => port::mp_msg(self, MP_GLOBAL_LOG, MSGL_FATAL, b"while waiting\n", &[]),
            b's' => self.active = Some(false),
            _ => {}
        }
        self.active.take().unwrap()
    }

    fn log_file_wakeup_broadcast(&mut self) {
        self.say("broadcast\n");
    }

    fn log_file_wakeup_destroy(&mut self) {
        self.say("destroy cond\n");
    }

    fn buffer_new(&mut self, state: MpLogBufferState) -> MpLogBuffer {
        self.buffers.push(Some(state));
        let id = self.buffers.len() as u64;
        self.say(&format!("init buffer {id}\n"));
        MpLogBuffer { id }
    }

    fn buffer_lock(&mut self, buffer: MpLogBuffer) -> MpLogBufferState {
        self.say(&format!("lock buffer {}\n", buffer.id));
        self.buffer_take(buffer)
    }

    fn buffer_unlock(&mut self, buffer: MpLogBuffer, state: MpLogBufferState) {
        self.say(&format!("unlock buffer {}\n", buffer.id));
        let slot = &mut self.buffers[buffer.id as usize - 1];
        assert!(slot.replace(state).is_none());
    }

    fn buffer_take(&mut self, buffer: MpLogBuffer) -> MpLogBufferState {
        self.buffers[buffer.id as usize - 1].take().unwrap()
    }

    fn buffer_free(&mut self, buffer: MpLogBuffer) {
        self.say(&format!("destroy buffer {}\n", buffer.id));
    }

    fn root_reload_counter_init(&mut self, value: u64) {
        self.root_counter = value;
    }

    fn root_reload_counter_relaxed(&mut self) -> u64 {
        self.root_counter
    }

    fn root_reload_counter(&mut self) -> u64 {
        self.root_counter
    }

    fn root_reload_counter_add(&mut self, value: u64) {
        self.root_counter += value;
    }

    fn log_reload_counter_relaxed(&mut self, log: MpLog) -> u64 {
        self.logs[log.id as usize].1
    }

    fn log_reload_counter_store(&mut self, log: MpLog, value: u64) {
        self.logs[log.id as usize].1 = value;
    }

    fn log_level_relaxed(&mut self, log: MpLog) -> i32 {
        self.logs[log.id as usize].0
    }

    fn log_level_store_relaxed(&mut self, log: MpLog, level: i32) {
        self.logs[log.id as usize].0 = level;
    }

    fn log_file(&mut self) -> MpFile {
        self.log_file
    }

    fn set_log_file(&mut self, file: MpFile) {
        self.log_file = file;
    }

    fn log_file_thread_create(&mut self, log_file_buffer: MpLogBuffer, log_file: MpFile) -> i32 {
        self.say("create thread\n");
        self.thread = Some((log_file_buffer, log_file));
        self.answers.create_result
    }

    /// The thread runs here, as in the shim.
    fn log_file_thread_join(&mut self) {
        self.say("join thread\n");
        let (buffer, file) = self.thread.unwrap();
        port::log_file_thread(self, buffer, file);
    }

    fn mp_thread_set_name(&mut self, name: &[u8]) {
        self.say(&format!("name {}\n", show(Some(name))));
    }

    fn wakeup_cb(&mut self, id: u64) {
        self.say(&format!("wakeup {id}\n"));
    }

    fn fopen(&mut self, path: &[u8], mode: &[u8]) -> MpFile {
        self.say(&format!(
            "fopen {} {}\n",
            show(Some(path)),
            show(Some(mode))
        ));
        if self.answers.fopen_fails {
            return NO_FILE;
        }
        self.files += 1;
        MpFile { id: 2 + self.files }
    }

    fn fclose(&mut self, file: MpFile) {
        self.say(&format!("fclose {}\n", file.id));
    }

    fn fprintf(&mut self, file: MpFile, format: &[u8], args: &[CArg<'_>]) {
        let text = vsnprintf(format, args).unwrap();
        self.say(&format!("fprintf {} {} ", file.id, text.len()));
        self.trace.extend(text);
    }

    fn fwrite(&mut self, data: &[u8], file: MpFile) {
        self.say(&format!("fwrite {} {} ", file.id, data.len()));
        self.trace.extend(data);
    }

    fn fflush(&mut self, file: MpFile) {
        self.say(&format!("fflush {}\n", file.id));
    }

    fn isatty(&mut self, fd: i32) -> bool {
        self.say(&format!("isatty {fd}\n"));
        self.answers.tty[fd as usize - 1]
    }

    fn terminal_in_background(&mut self) -> bool {
        self.say("background\n");
        self.answers.background
    }

    fn terminal_get_size(&mut self) -> (i32, i32) {
        self.say("size\n");
        self.answers.size
    }

    fn terminal_lock_output(&mut self) {
        self.say("term lock\n");
    }

    fn terminal_unlock_output(&mut self) {
        self.say("term unlock\n");
    }

    fn mp_time_sec(&mut self) -> u64 {
        self.say("sec\n");
        self.sec += 1_234.567_890_1;
        self.sec.to_bits()
    }

    fn mp_time_ns(&mut self) -> i64 {
        self.say("ns\n");
        self.ns += 1_234_567_890_123;
        self.ns
    }

    fn mp_get_user_path(&mut self, path: Option<&[u8]>) -> Option<Vec<u8>> {
        self.say(&format!("path {}\n", show(path)));
        if self.answers.no_path {
            return None;
        }
        path.map(<[u8]>::to_vec)
    }
}
