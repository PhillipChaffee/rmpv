//! Random calls on a whole logger.

use std::collections::BTreeMap;
use std::ffi::c_int;

use rmpv_common::msg::{self as port, MP_LOG_BUFFER_MSGL_TERM, MpLog, MpLogBuffer, MsgOpts};
use rmpv_common_difftest::run;
use rmpv_misc::cprintf::CArg;
use rmpv_misc_difftest::c;
use rmpv_misc_difftest::input::{self, Rng, cstring};

use super::world::Answers;
use super::{LEVELS, MODULES, Pair, message, ptr};

/// Random options.
pub(super) fn options(rng: &mut Rng) -> MsgOpts {
    let mut msg_levels = Vec::new();
    for _ in 0..rng.below(4) {
        msg_levels.push(rng.pick(&MODULES).to_vec());
        msg_levels.push(rng.pick(&LEVELS).to_vec());
    }
    let path = |rng: &mut Rng| {
        let paths = [None, Some(&b""[..]), Some(b"a.log"), Some(b"b.log")];
        rng.pick(&paths).map(<[u8]>::to_vec)
    };
    MsgOpts {
        verbose: rng.pick(&[0, 0, 0, 1, 2, 3, -1]),
        msg_really_quiet: rng.chance(8),
        msg_module: rng.chance(3),
        use_terminal: !rng.chance(4),
        msg_time: rng.chance(4),
        msg_color: rng.chance(2),
        msg_levels,
        log_file: path(rng),
        dump_stats: path(rng),
    }
}

/// Whether `mp_msg_log_buffer_resize` reads only slots with an entry.
fn resizes(pair: &mut Pair, buffer: MpLogBuffer, size: i32) -> bool {
    let b = pair.w.buffer(buffer);
    let kept = b.capacity < size && b.entry0 + b.num_entries <= b.capacity;
    kept || b.capacity == size || (0..b.num_entries).all(|n| b.entries[n as usize].is_some())
}

/// `mp_msg_log_buffer_resize`, where the C reads no slot without an entry:
/// whether it was called.
pub(super) fn resize(pair: &mut Pair, buffer: MpLogBuffer, size: i32) -> bool {
    let called = resizes(pair, buffer, size);
    if called {
        c!(dt_mp_msg_log_buffer_resize(buffer.id as c_int, size));
        port::mp_msg_log_buffer_resize(&mut pair.w, buffer, size);
    }
    called
}

/// Whether `prepare_prefix` fails its assertion in this state: the last
/// status line went to an output that is no terminal, which counts its lines
/// in `status_lines` only, and the output is a terminal now.
fn aborts(pair: &mut Pair) -> bool {
    let root = pair.w.root();
    let tty = root.isatty[port::term_msg_fileno(root, 0) as usize];
    tty && root.blank_lines < root.status_lines
}

/// `mp_msg` with a random format.
fn send(pair: &mut Pair, rng: &mut Rng) {
    let log = rng.below(pair.logs as usize) as u64;
    let lev = rng.below(9) as i32;
    let (a, b) = (message(rng), message(rng));
    let args = [CArg::Str(Some(&a)), CArg::Str(Some(&b))];
    match rng.below(8) {
        0..=2 => pair.msg_args(log, lev, b"%s\n", &args),
        3 => pair.msg_args(log, lev, b"%s%s\n", &args),
        4 => pair.msg_args(log, lev, b"%s\xc2\x92t0%s", &args),
        5 => {
            let args = [
                CArg::Int(rng.int()),
                args[0],
                CArg::Double(1.5f64.to_bits()),
            ];
            pair.msg_args(log, lev, b"%d %s %f\n", &args);
        }
        // glibc fails: the width is no int.
        6 => pair.msg_args(log, lev, b"%2147483648d%s\n", &args),
        _ => pair.msg(log, lev, &a),
    }
}

const fn answers(rng: &mut Rng) -> Answers {
    let width = rng.pick(&[0, 1, 2, 7, 40, 80]);
    Answers {
        tty: [!rng.chance(3), !rng.chance(3)],
        background: rng.chance(5),
        size: (width, width),
        fopen_fails: rng.chance(6),
        create_result: if rng.chance(8) { 11 } else { 0 },
        no_path: rng.chance(8),
    }
}

/// A call that changes or asks the state of the logger.
fn control(pair: &mut Pair, rng: &mut Rng) -> &'static str {
    let id = rng.below(pair.logs as usize) as u64;
    let (log, c_log) = (MpLog { id }, id as c_int);
    let flag = rng.chance(2);
    match rng.below(11) {
        0 | 1 => {
            let opts = options(rng);
            pair.update(&opts);
            "mp_msg_update_msglevels"
        }
        2 => {
            pair.answer(answers(rng));
            "the world"
        }
        3 => {
            log_new(pair, rng, id);
            "mp_log_new"
        }
        4 => {
            let lev = rng.below(14) as i32 - 3;
            c!(dt_mp_msg_set_max_level(c_log, lev));
            port::mp_msg_set_max_level(&mut pair.w, log, lev);
            "mp_msg_set_max_level"
        }
        5 => {
            c!(dt_mp_msg_flush_status_line(c_log, flag));
            port::mp_msg_flush_status_line(&mut pair.w, log, flag);
            "mp_msg_flush_status_line"
        }
        6 => {
            let title = (!rng.chance(4)).then(|| input::text(rng, 10));
            let c_title = title.as_deref().map(cstring);
            c!(dt_mp_msg_set_term_title(c_log, ptr(c_title.as_ref())));
            port::mp_msg_set_term_title(&mut pair.w, log, title.as_deref());
            "mp_msg_set_term_title"
        }
        7 => {
            let has = port::mp_msg_has_status_line(&mut pair.w);
            assert_eq!(c!(dt_mp_msg_has_status_line()), has);
            let has = port::mp_msg_has_log_file(&mut pair.w);
            assert_eq!(c!(dt_mp_msg_has_log_file()), has);
            "mp_msg_has_status_line"
        }
        8 => {
            c!(dt_mp_msg_force_stderr(flag));
            port::mp_msg_force_stderr(&mut pair.w, flag);
            "mp_msg_force_stderr"
        }
        9 => {
            c!(dt_mp_msg_set_early_logging(flag));
            port::mp_msg_set_early_logging(&mut pair.w, flag);
            "mp_msg_set_early_logging"
        }
        _ => {
            let lev = rng.below(9) as i32;
            assert_eq!(
                c!(dt_mp_msg_test(c_log, lev)),
                port::mp_msg_test(&mut pair.w, log, lev)
            );
            let level = port::mp_msg_level(&mut pair.w, log);
            assert_eq!(c!(dt_mp_msg_level(c_log)), level);
            "mp_msg_level"
        }
    }
}

/// `mp_log_new` with the log `parent` as the parent.
fn log_new(pair: &mut Pair, rng: &mut Rng, parent: u64) {
    let name = (!rng.chance(6)).then(|| {
        let mut name = rng.pick(&[&b""[..], b"", b"!", b"/", b"!/"]).to_vec();
        if !rng.chance(4) {
            name.extend(rng.pick(&MODULES));
        }
        cstring(&name)
    });
    let c_number = c!(dt_mp_log_new(parent as c_int, ptr(name.as_ref())));
    let log = port::mp_log_new(&pair.w.root().logs[parent as usize], name.as_deref());
    let id = pair.w.add_log(log).id;
    assert_eq!(c_number as u64, id);
    pair.logs = pair.logs.max(id + 1);
}

/// A call on the buffers of the clients.
fn buffers(pair: &mut Pair, rng: &mut Rng) -> &'static str {
    if pair.buffers.is_empty() || rng.chance(5) {
        let level = if rng.chance(3) {
            MP_LOG_BUFFER_MSGL_TERM
        } else {
            rng.below(9) as i32
        };
        pair.buffer_new(1 + rng.below(9) as i32, level, rng.below(3) as u64);
        return "mp_msg_log_buffer_new";
    }
    let n = rng.below(pair.buffers.len());
    let buffer = pair.buffers[n];
    match rng.below(8) {
        0 => {
            pair.buffer_destroy(n);
            "mp_msg_log_buffer_destroy"
        }
        1 | 2 => {
            if resize(pair, buffer, 1 + rng.below(12) as i32) {
                "mp_msg_log_buffer_resize"
            } else {
                "a resize that is skipped"
            }
        }
        3 => {
            let silent = rng.chance(2);
            c!(dt_mp_msg_log_buffer_set_silent(buffer.id as c_int, silent));
            port::mp_msg_log_buffer_set_silent(&mut pair.w, buffer, silent);
            "mp_msg_log_buffer_set_silent"
        }
        _ => {
            pair.buffer_read(buffer);
            "mp_msg_log_buffer_read"
        }
    }
}

#[test]
#[expect(
    clippy::print_stdout,
    reason = "the report lines go through print!, as in rmpv_common_difftest::run"
)]
fn sequences() {
    let mut counts = BTreeMap::new();
    let mut ended = 0;
    run("mp_msg_uninit", 220, 20_000, |rng| {
        let mut pair = Pair::new();
        pair.answer(answers(rng));
        for _ in 0..rng.below(40) {
            if aborts(&mut pair) {
                ended += 1;
                return;
            }
            let script = input::text(rng, 2)
                .iter()
                .map(|b| b"dn"[usize::from(b % 2)])
                .collect::<Vec<_>>();
            let what = match rng.below(20) {
                0..=10 => {
                    pair.scripted(&script, |pair| send(pair, rng));
                    "mp_msg"
                }
                11..=15 => control(&mut pair, rng),
                _ => buffers(&mut pair, rng),
            };
            pair.check(what);
            *counts.entry(what).or_insert(0) += 1;
        }
        if aborts(&mut pair) {
            ended += 1;
            return;
        }
        pair.uninit();
    });
    for (what, count) in counts {
        println!("difftest {what}: {count} inputs agree");
    }
    println!("difftest sequences: {ended} ended where the C fails an assertion");
}
