//! `common/msg.c`.
//!
//! `files` runs both with their threads and files. `sequences` runs random calls on one logger of each side. After every
//! call it compares the result, the trace of the calls outside, and the whole
//! state. The other tests run one function, `static` ones too, on inputs made
//! for it. `world` is the port's world and `shim/static_msg.c` the C's.

mod files;
mod sequences;
mod world;

use std::ffi::{c_char, c_int};
use std::ptr::{null, null_mut};

use rmpv_common::msg::{
    self as port, MP_GLOBAL_LOG, MP_LOG_BUFFER_MSGL_LOGFILE, MP_LOG_BUFFER_MSGL_TERM, MSGL_MAX,
    MSGL_STATS, MSGL_STATUS, MpLogBuffer, MpLogBufferRef, MpLogOwner, MsgOpts, WakeupCb,
};
use rmpv_common_difftest::{N, opt_cstr, run, show};
use rmpv_misc_difftest::ffi::Bstr;
use rmpv_misc_difftest::input::{self, Rng, cstring};
use rmpv_misc_difftest::{c, take_malloced};

use world::{Answers, World};

/// The pointer of an optional C string that has its NUL.
fn ptr(s: Option<&Vec<u8>>) -> *const c_char {
    s.map_or(null(), |s| s.as_ptr().cast())
}

/// Names of modules, which are often a prefix of each other.
const MODULES: [&[u8]; 9] = [
    b"all",
    b"ffmpeg",
    b"ffmpeg/video",
    b"ff",
    b"vo",
    b"vo/gpu",
    b"global",
    b"cplayer/",
    b"",
];

/// Names of levels, and two that are none.
const LEVELS: [&[u8]; 12] = [
    b"fatal", b"error", b"warn", b"info", b"status", b"v", b"debug", b"trace", b"stats", b"no",
    b"WARN", b"debu",
];

/// The same logger on both sides.
struct Pair {
    w: World,
    owner: MpLogOwner,
    /// The number of logs, of which 0 is `mp_null_log`.
    logs: u64,
    /// The buffers of clients.
    buffers: Vec<MpLogBuffer>,
}

impl Pair {
    /// `mp_msg_init` on both sides.
    fn new() -> Self {
        c!(dt_mp_msg_init());
        let mut w = World::new();
        let mut owner = port::new_owner();
        port::mp_msg_init(&mut w, &mut owner);
        let mut pair = Self {
            w,
            owner,
            logs: 2,
            buffers: Vec::new(),
        };
        pair.check("mp_msg_init");
        pair
    }

    /// Compares what both sides called outside, and the state they are in.
    fn check(&mut self, what: &str) {
        c!(dt_msg_state());
        self.w.say_state(&self.owner);
        self.check_trace(what);
    }

    /// Compares what both sides called outside.
    fn check_trace(&mut self, what: &str) {
        let mut len = 0;
        let data = c!(dt_msg_trace(&raw mut len));
        let c_trace = if data.is_null() {
            Vec::new()
        } else {
            take_malloced(data, len)
        };
        let trace = std::mem::take(&mut self.w.trace);
        if c_trace != trace {
            let at = c_trace
                .iter()
                .zip(&trace)
                .take_while(|(a, b)| a == b)
                .count();
            let from = at.saturating_sub(200);
            let part = |s: &[u8]| show(&s[from.min(s.len())..(at + 200).min(s.len())]);
            panic!(
                "{what}: the traces differ at byte {at}\nC:    {}\nport: {}",
                part(&c_trace),
                part(&trace)
            );
        }
    }

    /// What the calls outside answer from now on.
    fn answer(&mut self, a: Answers) {
        let v = [
            c_int::from(a.tty[0]),
            c_int::from(a.tty[1]),
            c_int::from(a.background),
            a.size.0,
            a.size.1,
            c_int::from(a.fopen_fails),
            a.create_result,
            c_int::from(a.no_path),
        ];
        c!(dt_msg_world(v.as_ptr()));
        self.w.answers = a;
    }

    /// Runs `f` while each wait does the next thing of `script`.
    fn scripted(&mut self, script: &[u8], f: impl FnOnce(&mut Self)) {
        let c_script = cstring(script);
        c!(dt_msg_script(c_script.as_ptr().cast()));
        self.w.script = Vec::from(script).into_iter();
        f(self);
        c!(dt_msg_script(c"".as_ptr()));
        self.w.script = Vec::new().into_iter();
    }

    /// `mp_msg(log, lev, "%s", text)`.
    fn msg(&mut self, log: u64, lev: i32, text: &[u8]) {
        self.msg_args(
            log,
            lev,
            b"%s",
            &[rmpv_misc::cprintf::CArg::Str(Some(text))],
        );
    }

    fn msg_args(
        &mut self,
        log: u64,
        lev: i32,
        format: &[u8],
        args: &[rmpv_misc::cprintf::CArg<'_>],
    ) {
        let slots = rmpv_common_difftest::slots::Slots::of(args);
        let c_format = cstring(format);
        c!(dt_mp_msg(
            log as c_int,
            lev,
            c_format.as_ptr().cast(),
            slots.ints.as_ptr(),
            slots.dbls.as_ptr()
        ));
        port::mp_msg(&mut self.w, port::MpLog { id: log }, lev, format, args);
    }

    /// `mp_msg_update_msglevels`.
    fn update(&mut self, opts: &MsgOpts) {
        let v = [
            opts.verbose,
            c_int::from(opts.msg_really_quiet),
            c_int::from(opts.msg_module),
            c_int::from(opts.use_terminal),
            c_int::from(opts.msg_time),
            c_int::from(opts.msg_color),
        ];
        let levels: Vec<_> = opts.msg_levels.iter().map(|s| cstring(s)).collect();
        let mut level_ptrs: Vec<_> = levels.iter().map(|s| ptr(Some(s))).collect();
        level_ptrs.push(null());
        let log_file = opts.log_file.as_deref().map(cstring);
        let dump_stats = opts.dump_stats.as_deref().map(cstring);
        c!(dt_mp_msg_update_msglevels(
            v.as_ptr(),
            level_ptrs.as_ptr(),
            ptr(log_file.as_ref()),
            ptr(dump_stats.as_ref())
        ));
        port::mp_msg_update_msglevels(&mut self.w, &mut self.owner, opts);
    }

    /// `mp_msg_log_buffer_new`; `cb` is 0 for no callback.
    fn buffer_new(&mut self, size: i32, level: i32, cb: u64) -> MpLogBuffer {
        let c_number = c!(dt_mp_msg_log_buffer_new(size, level, cb as c_int));
        let wakeup = if cb == 0 {
            WakeupCb::Unset
        } else {
            WakeupCb::Client(cb)
        };
        let buffer = port::mp_msg_log_buffer_new(&mut self.w, size, level, wakeup);
        assert_eq!(c_number as u64, buffer.id);
        self.buffers.push(buffer);
        buffer
    }

    /// `mp_msg_log_buffer_read`: whether there was an entry.
    fn buffer_read(&mut self, buffer: MpLogBuffer) -> bool {
        c!(dt_mp_msg_log_buffer_read(buffer.id as c_int));
        let entry = port::mp_msg_log_buffer_read(&mut self.w, buffer);
        if let Some(e) = &entry {
            self.w.say_entry(e);
        }
        entry.is_some()
    }

    fn buffer_destroy(&mut self, n: usize) {
        let buffer = self.buffers.remove(n);
        c!(dt_mp_msg_log_buffer_destroy(buffer.id as c_int));
        port::mp_msg_log_buffer_destroy(&mut self.w, Some(buffer));
    }

    /// `mp_msg_uninit`, after the clients gave their buffers back.
    fn uninit(mut self) {
        while !self.buffers.is_empty() {
            self.buffer_destroy(0);
        }
        c!(dt_mp_msg_uninit());
        port::mp_msg_uninit(&mut self.w, &mut self.owner);
        assert_eq!(self.owner, port::new_owner());
        self.check_trace("mp_msg_uninit");
    }

    /// Gives the root the same random state on both sides.
    fn random_root(&mut self, rng: &mut Rng) {
        let mut flag = || c_int::from(rng.chance(2));
        let [term, module, time, color1, color2, tty1, tty2, stderr] =
            std::array::from_fn(|_| flag());
        let status = if rng.chance(3) {
            0
        } else {
            rng.below(5) as i32
        };
        let blank = status + rng.below(4) as i32;
        let verbose = rng.below(3) as i32;
        let indent = rng.below(25) as i32;
        let level = rng.below(10) as i32 - 1;
        let v = [
            term, module, time, blank, status, color1, color2, tty1, tty2, verbose, stderr, indent,
            level,
        ];
        c!(dt_msg_set_root(v.as_ptr()));
        let root = self.w.root();
        root.use_terminal = term != 0;
        root.module = module != 0;
        root.show_time = time != 0;
        root.blank_lines = blank;
        root.status_lines = status;
        root.color = [false, color1 != 0, color2 != 0];
        root.isatty = [false, tty1 != 0, tty2 != 0];
        root.verbose = verbose;
        root.force_stderr = stderr != 0;
        root.module_indent = indent;
        root.logs[MP_GLOBAL_LOG.id as usize].terminal_level = level;
    }
}

/// Runs `case` on `count` random states of one root.
fn with_root(name: &str, seed: u64, count: usize, mut case: impl FnMut(&mut Pair, &mut Rng)) {
    let mut pair = Pair::new();
    run(name, seed, count, |rng| {
        pair.random_root(rng);
        case(&mut pair, rng);
        pair.check(name);
    });
    pair.uninit();
}

/// Text with what the logger looks for: newlines, the mark of a line that is
/// cut, escape sequences, control characters and broken UTF-8.
fn message(rng: &mut Rng) -> Vec<u8> {
    let mut s = Vec::new();
    for _ in 0..rng.below(6) {
        match rng.below(12) {
            0..=2 => s.push(b'\n'),
            3 => s.extend(b"\n\xc2\x92t0"),
            4 => s.extend(b"\x1b[31;1m"),
            5 => s.extend(rng.pick(&[&b"\x1b[2K"[..], b"\x1b[", b"\x1b[38:5:1", b"\x1b]0;t\x07"])),
            6 => s.extend(vec![b'x'; rng.below(90)]),
            7 => s.extend(rng.pick(&[
                &b"\xc2\x92t0"[..],
                b"\xc2",
                b"\xc2\x85",
                b"\x9b",
                b"\xe2\x82",
                b"\xf0\x9f",
            ])),
            8 => s.extend(input::text(rng, 10)),
            _ => s.extend(input::utf8ish(rng, 8)),
        }
    }
    s.retain(|&b| b != 0);
    s
}

#[test]
fn match_mod() {
    run("match_mod", 200, N, |rng| {
        let name = cstring(rng.pick(&MODULES));
        let name = if rng.chance(3) {
            cstring(&input::text(rng, 6))
        } else {
            name
        };
        let module = if rng.chance(3) {
            cstring(&input::part_of(rng, &name[..name.len() - 1]))
        } else {
            cstring(rng.pick(&MODULES))
        };
        let want = c!(dt_match_mod(ptr(Some(&name)), ptr(Some(&module))));
        assert_eq!(want, port::match_mod(&name, &module), "{}", show(&name));
    });
}

#[test]
fn mp_msg_find_level() {
    run("mp_msg_find_level", 201, N, |rng| {
        let level = rng.pick(&LEVELS);
        let s = cstring(&if rng.chance(2) {
            level.to_vec()
        } else {
            input::near(rng, level)
        });
        let want = c!(dt_mp_msg_find_level(ptr(Some(&s))));
        assert_eq!(want, port::mp_msg_find_level(&s), "{}", show(&s));
    });
    for n in 0..=MSGL_MAX {
        let name = opt_cstr(c!(dt_log_level_name(n))).unwrap();
        assert_eq!(name, port::mp_log_levels(n));
        assert_eq!(c!(dt_mpv_log_level(n)), port::MP_MPV_LOG_LEVELS[n as usize]);
    }
}

#[test]
fn outputs() {
    with_root("term_msg_fileno", 202, N / 10, |pair, rng| {
        let lev = rng.below(9) as i32;
        let root = pair.w.root();
        assert_eq!(
            c!(dt_term_msg_fileno(lev)),
            port::term_msg_fileno(root, lev)
        );
        assert_eq!(
            c!(dt_term_msg_fp(lev)) as u64,
            port::term_msg_fp(root, lev).id
        );
        assert_eq!(
            c!(dt_is_status_output(lev)),
            port::is_status_output(root, lev)
        );
    });
}

#[test]
fn test_terminal_level() {
    with_root("test_terminal_level", 203, N / 10, |pair, rng| {
        let lev = rng.below(9) as i32;
        pair.answer(Answers {
            background: rng.chance(2),
            ..Answers::default()
        });
        let want = c!(dt_test_terminal_level(lev));
        let root = pair.w.root().clone();
        let got = port::test_terminal_level(&mut pair.w, &root, MP_GLOBAL_LOG, lev);
        assert_eq!(want, got);
    });
}

#[test]
fn prepare_prefix() {
    with_root("prepare_prefix", 204, N, |pair, rng| {
        let lev = if rng.chance(2) {
            MSGL_STATUS
        } else {
            rng.below(8) as i32
        };
        let lines = rng.below(7) as i32;
        c!(dt_prepare_prefix(lev, lines));
        let mut out = b"old".to_vec();
        port::prepare_prefix(pair.w.root(), &mut out, lev, lines);
        pair.w.give(&out);
    });
}

#[test]
fn colors() {
    let mut pair = Pair::new();
    for color in -20..30 {
        c!(dt_set_term_color(color));
        let mut out = Vec::new();
        port::set_term_color(&mut out, color);
        pair.w.give(&out);
        pair.check_trace("set_term_color");
    }
    for lev in 0..8 {
        c!(dt_set_msg_color(lev));
        let mut out = Vec::new();
        port::set_msg_color(&mut out, lev);
        pair.w.give(&out);
        pair.check_trace("set_msg_color");
    }
    pair.uninit();
}

#[test]
fn pretty_print_module() {
    with_root("pretty_print_module", 205, N / 2, |pair, rng| {
        let lev = rng.below(8) as i32;
        let prefix = cstring(&input::text(rng, 30));
        c!(dt_pretty_print_module(ptr(Some(&prefix)), lev));
        let mut out = Vec::new();
        port::pretty_print_module(pair.w.root(), &mut out, &prefix, lev);
        pair.w.give(&out);
    });
}

#[test]
fn append_terminal_line() {
    with_root("append_terminal_line", 206, N, |pair, rng| {
        let lev = rng.below(8) as i32;
        let (text, before) = (message(rng), input::text(rng, 5));
        let term_w = rng.pick(&[1, 2, 3, 4, 10, 40, i32::MAX]);
        let want = c!(dt_append_terminal_line(
            1,
            lev,
            Bstr::of(&text),
            Bstr::of(&before),
            term_w
        ));
        let mut out = before;
        let mut root = pair.w.root().clone();
        let got = port::append_terminal_line(
            &mut pair.w,
            &mut root,
            MP_GLOBAL_LOG,
            lev,
            &text,
            &mut out,
            term_w,
        );
        *pair.w.root() = root;
        pair.w.give(&out);
        assert_eq!(want, got, "{}", show(&text));
    });
}

#[test]
fn write_term_msg() {
    with_root("write_term_msg", 207, N, |pair, rng| {
        let lev = if rng.chance(3) {
            MSGL_STATUS
        } else {
            rng.below(8) as i32
        };
        let width = rng.pick(&[0, 1, 2, 5, 40, 80]);
        pair.answer(Answers {
            background: rng.chance(4),
            size: (width, width),
            ..Answers::default()
        });
        let text = message(rng);
        c!(dt_write_term_msg(1, lev, Bstr::of(&text)));
        let mut root = pair.w.root().clone();
        let mut out = b"old".to_vec();
        port::write_term_msg(&mut pair.w, &mut root, MP_GLOBAL_LOG, lev, &text, &mut out);
        *pair.w.root() = root;
        pair.w.give(&out);
        // An unfinished line would grow for ever, so the next message ends it.
        pair.msg(1, lev, b"\n");
    });
}

#[test]
fn update_loglevel() {
    let mut pair = Pair::new();
    run("update_loglevel", 216, N / 10, |rng| {
        let mut opts = sequences::options(rng);
        opts.log_file = None;
        pair.update(&opts);
        let file = if rng.chance(2) { 0 } else { 9 };
        c!(dt_update_loglevel(1, file as c_int));
        rmpv_common::host::MsgHost::set_log_file(&mut pair.w, port::MpFile { id: file });
        port::update_loglevel(&mut pair.w, MP_GLOBAL_LOG);
        rmpv_common::host::MsgHost::set_log_file(&mut pair.w, port::NO_FILE);
        pair.check("update_loglevel");
    });
    pair.uninit();
}

#[test]
fn dump_stats() {
    let mut pair = Pair::new();
    run("dump_stats", 208, N / 10, |rng| {
        let mut opts = sequences::options(rng);
        opts.log_file = None;
        pair.update(&opts);
        let lev = if rng.chance(2) {
            MSGL_STATS
        } else {
            rng.below(9) as i32
        };
        let text = input::text(rng, 20);
        c!(dt_dump_stats(lev, Bstr::of(&text)));
        let root = pair.w.root().clone();
        port::dump_stats(&mut pair.w, &root, lev, &text);
        pair.check("dump_stats");
    });
    pair.uninit();
}

#[test]
fn mp_msg_sanitize() {
    run("mp_msg_sanitize", 209, 3 * N, |rng| {
        let text = if rng.chance(2) {
            message(rng)
        } else {
            input::bytes(rng, 12)
        };
        let allow_sgr = rng.chance(2);
        let (mut want, mut got) = (text.clone(), text.clone());
        let mut view = Bstr::of_mut(&mut want);
        c!(dt_mp_msg_sanitize(&raw mut view, allow_sgr));
        port::mp_msg_sanitize(&mut got, allow_sgr);
        assert_eq!(want, got, "{}", show(&text));
    });
}

#[test]
fn utf8_tail_start() {
    run("utf8_tail_start", 210, N, |rng| {
        let text = if rng.chance(2) {
            input::utf8ish(rng, 4)
        } else {
            input::bytes(rng, 6)
        };
        let want = c!(dt_utf8_tail_start(Bstr::of(&text)));
        assert_eq!(want, port::utf8_tail_start(&text), "{}", show(&text));
    });
}

#[test]
fn check_new_path() {
    let mut pair = Pair::new();
    run("check_new_path", 211, N / 10, |rng| {
        let path = |rng: &mut Rng| {
            let s = rng.pick(&[
                None,
                Some(&b""[..]),
                Some(b"a"),
                Some(b"a.log"),
                Some(b"b.log"),
            ]);
            s.map(<[u8]>::to_vec)
        };
        let (opt, mut current) = (path(rng), path(rng));
        pair.answer(Answers {
            no_path: rng.chance(4),
            ..Answers::default()
        });
        let c_opt = opt.as_deref().map(cstring);
        let c_current = current.as_deref().map(cstring);
        let mut c_path = null_mut();
        let want = c!(dt_check_new_path(
            ptr(c_opt.as_ref()),
            ptr(c_current.as_ref()),
            &raw mut c_path
        ));
        let got = port::check_new_path(&mut pair.w, opt.as_deref(), &mut current);
        assert_eq!((want, opt_cstr(c_path)), (got, current));
        c!(free(c_path.cast()));
        pair.check_trace("check_new_path");
    });
    pair.uninit();
}

#[test]
fn destroy_log() {
    run("destroy_log", 212, N / 10, |rng| {
        let levels = rng.below(1 << 9);
        let mut log = port::mp_log_new(&port::null_log(), None);
        log.partial = (0..9)
            .map(|lev| {
                if levels >> lev & 1 == 1 {
                    b"x".to_vec()
                } else {
                    Vec::new()
                }
            })
            .collect();
        let before = log.partial.iter().filter(|p| !p.is_empty()).count();
        port::destroy_log(&mut log);
        let after = log.partial.iter().filter(|p| !p.is_empty()).count();
        assert_eq!(c!(dt_destroy_log(levels as c_int)) as usize, before - after);
    });
}

/// The calls on one buffer: full and empty, wrapped and not, and resized.
#[test]
fn log_buffer() {
    run("log_buffer_read", 213, N / 10, |rng| {
        let mut pair = Pair::new();
        let size = 1 + rng.below(5) as i32;
        let buffer = pair.buffer_new(size, port::MSGL_DEBUG, rng.below(2) as u64);
        for n in 0..rng.below(25) {
            let number = buffer.id as c_int;
            match rng.below(12) {
                0..=6 => pair.msg(1, rng.below(8) as i32, format!("{n}\n").as_bytes()),
                7 => {
                    let full = port::log_buffer_full(&mut pair.w, buffer);
                    assert_eq!(c!(dt_log_buffer_full(number)), full);
                }
                8 if pair.w.buffer(buffer).num_entries > 0 => {
                    c!(dt_log_buffer_read(number));
                    let entry = port::log_buffer_read(pair.w.buffer(buffer));
                    pair.w.say_entry(&entry);
                }
                9 => {
                    let silent = rng.chance(2);
                    c!(dt_mp_msg_log_buffer_set_silent(number, silent));
                    port::mp_msg_log_buffer_set_silent(&mut pair.w, buffer, silent);
                }
                10 => {
                    sequences::resize(&mut pair, buffer, 1 + rng.below(8) as i32);
                }
                _ => {
                    pair.buffer_read(buffer);
                }
            }
            pair.check("log_buffer");
        }
        pair.uninit();
    });
}

/// A full buffer of the log file: who waits, and what wakes them.
#[test]
fn full_log_file_buffer() {
    run("write_msg_to_buffers", 214, N / 200, |rng| {
        let mut pair = Pair::new();
        pair.update(&MsgOpts {
            log_file: Some(b"a.log".to_vec()),
            use_terminal: false,
            ..sequences::options(rng)
        });
        for _ in 0..100 {
            pair.msg(1, port::MSGL_DEBUG, b"x\n");
        }
        pair.check("100 messages");
        for _ in 0..rng.below(6) {
            let script: Vec<u8> = (0..rng.below(4)).map(|_| rng.pick(b"dnn")).collect();
            pair.scripted(&script, |pair| pair.msg(1, 0, b"waits\nagain\n"));
            pair.check("a full buffer");
        }
        pair.uninit();
    });
}

/// The early buffer that a client takes over, after more messages than it
/// has room for. The C hands them out newest first.
#[test]
fn early_buffer_taken_over() {
    let mut pair = Pair::new();
    c!(dt_mp_msg_set_early_logging(true));
    port::mp_msg_set_early_logging(&mut pair.w, true);
    for n in 0..103 {
        pair.msg(1, port::MSGL_INFO, format!("{n}\n").as_bytes());
    }
    let buffer = pair.buffer_new(1000, MP_LOG_BUFFER_MSGL_TERM, 7);
    pair.check("mp_msg_log_buffer_new");
    let mut texts = Vec::new();
    while let Some(e) = port::mp_msg_log_buffer_read(&mut pair.w, buffer) {
        c!(dt_mp_msg_log_buffer_read(buffer.id as c_int));
        pair.w.say_entry(&e);
        pair.check_trace("mp_msg_log_buffer_read");
        texts.push(String::from_utf8(e.text).unwrap());
    }
    // The read that ended the loop, for the C.
    c!(dt_mp_msg_log_buffer_read(buffer.id as c_int));
    pair.check("the last mp_msg_log_buffer_read");
    assert_eq!(
        texts[0],
        "log message buffer overflow: 3 messages skipped\n"
    );
    assert_eq!((texts[1].as_str(), texts[100].as_str()), ("102\n", "3\n"));
    c!(dt_mp_msg_set_early_logging(false));
    port::mp_msg_set_early_logging(&mut pair.w, false);
    pair.uninit();
}

/// The index of a client's buffer in the root, for the tests that look.
fn level_of(buffers: &[MpLogBufferRef], buffer: MpLogBuffer) -> i32 {
    buffers.iter().find(|b| b.buffer == buffer).unwrap().level
}

#[test]
fn log_file_thread() {
    run("log_file_thread", 215, N / 100, |rng| {
        let mut pair = Pair::new();
        pair.update(&MsgOpts {
            log_file: Some(b"a.log".to_vec()),
            use_terminal: false,
            ..sequences::options(rng)
        });
        let buffer = pair.owner.log_file_buffer.unwrap();
        assert_eq!(
            level_of(&pair.w.root().buffers, buffer),
            MP_LOG_BUFFER_MSGL_LOGFILE
        );
        for _ in 0..rng.below(5) {
            pair.msg(1, port::MSGL_DEBUG, b"before\n");
        }
        let script: Vec<u8> = (0..rng.below(6)).map(|_| rng.pick(b"mn")).collect();
        pair.scripted(&script, |pair| {
            c!(dt_log_file_thread());
            let file = rmpv_common::host::MsgHost::log_file(&mut pair.w);
            port::log_file_thread(&mut pair.w, buffer, file);
        });
        pair.check("log_file_thread");
        pair.uninit();
    });
}
