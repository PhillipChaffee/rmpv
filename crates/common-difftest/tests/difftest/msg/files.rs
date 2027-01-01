//! The logger of each side with its real threads and files: two threads
//! write to a log file and a stats file.
//!
//! Times differ from run to run, and so does the order of two threads. And
//! at the end both sides lose what the log file's buffer still holds, at
//! most 100 messages. So the test compares each thread's lines, without the
//! times, and the common start of them in the log file.

use std::path::{Path, PathBuf};

use rmpv_common::msg::{
    self as port, MP_GLOBAL_LOG, MSGL_DEBUG, MSGL_INFO, MSGL_STATS, MpLog, MsgOpts,
};
use rmpv_common::real::logger::{LogHost, Outside};
use rmpv_misc::cprintf::CArg;
use rmpv_misc_difftest::{c, input::cstring};

/// The messages of one thread. With a full buffer, the writers wait.
const COUNT: i32 = 1000;

/// What the buffer of the log file holds.
const FILE_BUF: usize = 100;

fn write_messages(h: &mut LogHost, log: MpLog) {
    for n in 0..COUNT {
        let args = [CArg::Int(n)];
        port::mp_msg(h, log, MSGL_DEBUG, b"message %d\n", &args);
        port::mp_msg(h, log, MSGL_STATS, b"stat %d", &args);
    }
}

/// `dt_msg_files` of `shim/msg_files.c`.
fn run_port(log_file: &[u8], dump_stats: &[u8]) {
    let mut h = LogHost::new(Outside::default());
    let mut owner = port::new_owner();
    port::mp_msg_init(&mut h, &mut owner);
    port::mp_msg_set_early_logging(&mut h, true);
    let a = h.mp_log_new(MP_GLOBAL_LOG, Some(b"a"));
    let b = h.mp_log_new(MP_GLOBAL_LOG, Some(b"b"));
    port::mp_msg(&mut h, a, MSGL_INFO, b"early\n", &[]);
    let opts = MsgOpts {
        verbose: 0,
        msg_really_quiet: false,
        msg_module: false,
        use_terminal: false,
        msg_time: false,
        msg_color: false,
        msg_levels: Vec::new(),
        log_file: Some(log_file.to_vec()),
        dump_stats: Some(dump_stats.to_vec()),
    };
    port::mp_msg_update_msglevels(&mut h, &mut owner, &opts);
    port::mp_msg_set_early_logging(&mut h, false);
    let mut h2 = h.clone();
    let writer = std::thread::spawn(move || write_messages(&mut h2, b));
    write_messages(&mut h, a);
    writer.join().unwrap();
    port::mp_msg_uninit(&mut h, &mut owner);
}

/// The lines of a log file without `[   0.123]`.
fn log_lines(path: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(path).unwrap();
    assert!(text.ends_with('\n'));
    let line = |l: &str| {
        let (time, rest) = l[1..].split_once(']').unwrap();
        assert!(l.starts_with('[') && time.len() >= 8 && time.trim().parse::<f64>().is_ok());
        rest.to_owned()
    };
    text.lines().map(line).collect()
}

/// The lines of a stats file without the time, sorted.
fn stats_lines(path: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(path).unwrap();
    let line = |l: &str| {
        let (time, rest) = l.split_once(' ').unwrap();
        assert!(time.parse::<i64>().unwrap() > 0);
        rest.to_owned()
    };
    let mut lines: Vec<_> = text.lines().map(line).collect();
    lines.sort();
    lines
}

/// The lines with `prefix`, which one thread wrote.
fn of_thread<'a>(lines: &'a [String], prefix: &str) -> Vec<&'a String> {
    lines.iter().filter(|l| l.contains(prefix)).collect()
}

#[test]
fn threads_and_files() {
    let path = |name: &str| -> PathBuf {
        std::env::temp_dir().join(format!("rmpv-dt-msg-{}-{name}", std::process::id()))
    };
    let [c_log, c_stats, log, stats] = ["c.log", "c.stats", "port.log", "port.stats"].map(path);
    let bytes = |p: &Path| p.as_os_str().as_encoded_bytes().to_vec();
    let c_path = |p: &Path| cstring(&bytes(p));
    c!(dt_msg_files(
        c_path(&c_log).as_ptr().cast(),
        c_path(&c_stats).as_ptr().cast(),
        COUNT
    ));
    run_port(&bytes(&log), &bytes(&stats));

    assert_eq!(stats_lines(&c_stats), stats_lines(&stats));
    assert_eq!(stats_lines(&stats).len(), 2 * COUNT as usize);

    let (c_lines, lines) = (log_lines(&c_log), log_lines(&log));
    assert_eq!(c_lines[0], "[i][a] early");
    for lines in [&c_lines, &lines] {
        assert!(
            lines.len() + FILE_BUF > 2 * COUNT as usize,
            "{}",
            lines.len()
        );
    }
    for thread in ["][a] ", "][b] "] {
        let (c_lines, lines) = (of_thread(&c_lines, thread), of_thread(&lines, thread));
        let both = c_lines.len().min(lines.len());
        assert!(both + FILE_BUF >= COUNT as usize);
        assert_eq!(c_lines[..both], lines[..both]);
    }
    for path in [c_log, c_stats, log, stats] {
        std::fs::remove_file(path).unwrap();
    }
}
