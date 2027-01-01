//! `common/stats.c` and `format_file_size`. Each test makes the same
//! contexts and entries on both sides, runs one function with scripted
//! clocks, and compares its result, every call it makes outside the file in
//! their order, and the whole state.

use std::ffi::{c_char, c_int, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr::{null, null_mut, without_provenance_mut};
use std::sync::atomic::{AtomicBool, Ordering};

use rmpv_common::global::MpvGlobal;
use rmpv_common::host::Host;
use rmpv_common::m_option;
use rmpv_common::real::RealHost;
use rmpv_common::stats::{
    self as port, MpThreadId, StatEntryPtr, StatValType, StatsBase, StatsCtxPtr,
};
use rmpv_common_difftest::host::ScriptHost;
use rmpv_common_difftest::log::{c_messages, port_messages};
use rmpv_common_difftest::{N, opt_cstr, run, show};
use rmpv_misc::node::{MPV_FORMAT_NODE_ARRAY, MPV_FORMAT_NONE, MpvNode, node_array_add, node_init};
use rmpv_misc_difftest::input::{self, Rng, cstring};
use rmpv_misc_difftest::node_wire::to_wire;
use rmpv_misc_difftest::{c, take_malloced};

/// Inputs per function: each makes a few contexts on both sides.
const WORLDS: usize = 20_000;

/// `enum val_type` in the order of its values.
const TYPES: [StatValType; 6] = [
    StatValType::Unset,
    StatValType::Static,
    StatValType::StaticSize,
    StatValType::Inc,
    StatValType::Time,
    StatValType::ThreadCpuTime,
];

fn type_number(val_type: StatValType) -> usize {
    TYPES.iter().position(|&t| t == val_type).unwrap()
}

/// The same base on both sides.
struct World {
    global: *mut c_void,
    /// The C's contexts by their number, NULL for one that was freed.
    c_ctxs: Vec<*mut c_void>,
    slot: Option<StatsBase>,
}

impl Drop for World {
    fn drop(&mut self) {
        for ctx in &self.c_ctxs {
            c!(ta_free(*ctx));
        }
        c!(ta_free(self.global));
    }
}

/// A prefix or a name. With the `/` between them, two entries of different
/// contexts can have one full name.
fn name(rng: &mut Rng) -> Vec<u8> {
    if rng.chance(8) {
        return cstring(&input::text(rng, 31));
    }
    let name = rng.pick(&[
        &b"a"[..],
        b"b",
        b"a/b",
        b"b/a",
        b"ab",
        b"",
        b"a/",
        b"B",
        b"\xff",
    ]);
    cstring(name)
}

/// A time in nanoseconds, or what a failing clock gives.
const fn time(rng: &mut Rng) -> i64 {
    let digits = rng.below(1000) as i64;
    match rng.below(12) {
        0 | 1 => 0,
        2 => -1,
        3 => -2,
        4 => digits,
        5 => digits * 1_000_000 + 2_000_000_000,
        6 => digits * 1_000_000_000_000_000,
        7 => 2_000_000_000 + rng.pick(&[-1, 0, 1]),
        8 => 500_000 + rng.pick(&[-1, 0, 1]),
        _ => digits * 1_234_567,
    }
}

/// The bits of a `double`.
fn value(rng: &mut Rng) -> u64 {
    match rng.below(6) {
        0 => rng.next_u64(),
        1 => rng
            .pick(&[
                0.0,
                -0.0,
                1e300,
                -1e300,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::NAN,
                -f64::NAN,
                9_223_372_036_854_775_807.0,
                9_223_372_036_854_774_784.0,
                -9_223_372_036_854_775_808.0,
            ])
            .to_bits(),
        2 => (rng.below(4096) as f64 / 4.0).to_bits(),
        _ => (rng.below(1 << 31) as f64 * 2_f64.powi(rng.below(24) as i32 - 12)).to_bits(),
    }
}

fn put(out: &mut Vec<u8>, v: i64) {
    out.extend(v.to_le_bytes());
}

fn put_str(out: &mut Vec<u8>, s: &[u8]) {
    out.extend((s.len() as u32).to_le_bytes());
    out.extend(s);
}

/// The port's side of `dt_stats_dump`.
fn dump(base: &StatsBase) -> Vec<u8> {
    let mut out = Vec::new();
    put(&mut out, i64::from(base.active));
    put(&mut out, base.last_time);
    for ctx in &base.list {
        put(&mut out, ctx.id as i64);
    }
    put(&mut out, -1);
    for e in &base.entries {
        put(&mut out, e.ctx.id as i64);
        put(&mut out, e.index as i64);
    }
    put(&mut out, -1);
    for ctx in &base.ctxs {
        let Some(ctx) = ctx else {
            put(&mut out, -1);
            continue;
        };
        put(&mut out, ctx.entries.len() as i64);
        put_str(&mut out, &ctx.prefix);
        for e in &ctx.entries {
            put_str(&mut out, &e.name);
            put_str(&mut out, &e.full_name);
            put(&mut out, type_number(e.val_type) as i64);
            put(&mut out, e.val_d as i64);
            put(&mut out, e.val_rt);
            put(&mut out, e.val_th);
            put(&mut out, e.time_start_ns);
            put(&mut out, e.cpu_start_ns);
            put(&mut out, e.thread_id.id as i64);
        }
    }
    out
}

impl World {
    /// A base without contexts.
    fn empty(rng: &mut Rng) -> Self {
        let id = rng.below(1000);
        let mut w = Self {
            global: c!(dt_stats_global_new(without_provenance_mut(id))),
            c_ctxs: Vec::new(),
            slot: None,
        };
        w.both(
            &[],
            |w| c!(stats_global_init(w.global)),
            |h, slot| port::stats_global_init(h, slot, MpvGlobal { id: id as u64 }),
        );
        w
    }

    /// A base with a few contexts and entries in any state.
    fn new(rng: &mut Rng) -> Self {
        let mut w = Self::empty(rng);
        for _ in 0..=rng.below(3) {
            w.create(&name(rng));
        }
        for _ in 0..rng.below(8) {
            let ctx = w.some_ctx(rng);
            w.raw_entry(rng, ctx);
        }
        // Without a query first, `entries` has to be made again.
        if rng.chance(2) {
            w.query(rng);
        }
        for _ in 0..rng.below(3) {
            let ctx = w.some_ctx(rng);
            w.raw_entry(rng, ctx);
        }
        let (active, last_time) = (!rng.chance(5), time(rng));
        c!(dt_stats_set_base(w.global, active, last_time));
        let base = w.slot.as_mut().unwrap();
        base.active = active;
        base.last_time = last_time;
        w
    }

    /// Runs the C and the port with the same answers of the clocks, and
    /// compares what they called, how many answers they took, and the state.
    fn both<T, U>(
        &mut self,
        answers: &[i64],
        c: impl FnOnce(&mut Self) -> T,
        r: impl FnOnce(&mut ScriptHost, &mut Option<StatsBase>) -> U,
    ) -> (T, U) {
        let mut host = ScriptHost {
            answers: answers.iter().rev().copied().collect(),
            ..ScriptHost::default()
        };
        let (mut c_ret, mut ret) = (None, None);
        c!(dt_stats_script(answers.as_ptr(), answers.len()));
        let want = c_messages(|| c_ret = Some(c(self)));
        let c_left = c!(dt_stats_script_end());
        let got = port_messages(|| ret = Some(r(&mut host, &mut self.slot)));
        assert_eq!(want, got);
        assert_eq!(c_left, host.answers.len());
        self.same();
        (c_ret.unwrap(), ret.unwrap())
    }

    /// Whether the state is the same on both sides.
    fn same(&self) {
        let Some(base) = &self.slot else {
            return;
        };
        c!(dt_stats_lock_expected(self.global));
        let mut len = 0;
        let data = c!(dt_stats_dump(
            self.global,
            self.c_ctxs.as_ptr(),
            self.c_ctxs.len() as c_int,
            &raw mut len
        ));
        let want = take_malloced(data, len);
        let got = dump(base);
        assert!(
            want == got,
            "C:\n{}\nport:\n{}\n{base:?}",
            show(&want),
            show(&got)
        );
    }

    fn create(&mut self, prefix: &[u8]) {
        self.both(
            &[],
            |w| {
                let ctx = c!(stats_ctx_create(
                    null_mut(),
                    w.global,
                    prefix.as_ptr().cast()
                ));
                w.c_ctxs.push(ctx);
            },
            |h, slot| port::stats_ctx_create(h, slot, prefix),
        );
    }

    fn free(&mut self, ctx: StatsCtxPtr) {
        self.both(
            &[],
            |w| {
                c!(ta_free(w.c_ctxs[ctx.id]));
                w.c_ctxs[ctx.id] = null_mut();
            },
            |h, slot| port::stats_ctx_free(h, slot.as_mut().unwrap(), ctx),
        );
    }

    /// A context that was not freed.
    fn some_ctx(&self, rng: &mut Rng) -> StatsCtxPtr {
        rng.pick(&self.slot.as_ref().unwrap().list)
    }

    /// A name that often is one of `ctx`.
    fn some_name(&self, rng: &mut Rng, ctx: StatsCtxPtr) -> Vec<u8> {
        let base = self.slot.as_ref().unwrap();
        let entries = &base.ctxs[ctx.id].as_ref().unwrap().entries;
        if entries.is_empty() || rng.chance(3) {
            return name(rng);
        }
        cstring(&entries[rng.below(entries.len())].name)
    }

    /// Gives a new entry, or an old one, any state.
    fn raw_entry(&mut self, rng: &mut Rng, ctx: StatsCtxPtr) {
        let name = name(rng);
        let val_type = rng.pick(&TYPES);
        let val_d = value(rng);
        let v = [time(rng), time(rng), time(rng), time(rng), time(rng)];
        c!(dt_stats_raw_entry(
            self.c_ctxs[ctx.id],
            name.as_ptr().cast(),
            type_number(val_type) as c_int,
            f64::from_bits(val_d),
            v.as_ptr()
        ));
        let base = self.slot.as_mut().unwrap();
        let p = port::find_entry(base, ctx, &name);
        let e = &mut base.ctxs[ctx.id].as_mut().unwrap().entries[p.index];
        e.val_type = val_type;
        e.val_d = val_d;
        e.val_rt = v[0];
        e.val_th = v[1];
        e.time_start_ns = v[2];
        e.cpu_start_ns = v[3];
        e.thread_id.id = v[4] as u64;
    }

    fn query(&mut self, rng: &mut Rng) {
        // One answer for the time and one for each entry, if it needs it.
        let count = self.slot.iter().flat_map(|b| &b.ctxs).flatten();
        let count = 1 + count.map(|ctx| ctx.entries.len()).sum::<usize>();
        let answers: Vec<_> = (0..count).map(|_| time(rng)).collect();
        let (want, got) = self.both(
            &answers,
            |w| {
                let mut len = 0;
                let data = c!(dt_stats_query(w.global, &raw mut len));
                take_malloced(data, len)
            },
            |h, slot| {
                let mut out = MpvNode::None;
                port::stats_global_query(h, slot, &mut out);
                to_wire(&out)
            },
        );
        assert!(
            want == got,
            "C:\n{}\nport:\n{}\n{answers:?}",
            show(&want),
            show(&got)
        );
    }

    /// Calls one of the functions that take a context and a name.
    fn call(&mut self, rng: &mut Rng, op: usize) {
        let ctx = self.some_ctx(rng);
        let name = &self.some_name(rng, ctx)[..];
        let c_name: *const c_char = name.as_ptr().cast();
        let c_ctx = self.c_ctxs[ctx.id];
        let val = value(rng);
        let c_val = f64::from_bits(val);
        // The port takes a name with its NUL or without.
        let name = &name[..name.len() - usize::from(rng.chance(2))];
        let val_type = rng.pick(&TYPES);
        let c_type = type_number(val_type) as c_int;
        let answers = [time(rng), time(rng), time(rng)];
        self.both(
            &answers,
            |_| match op {
                0 => c!(stats_value(c_ctx, c_name, c_val)),
                1 => c!(stats_size_value(c_ctx, c_name, c_val)),
                2 => c!(dt_stats_static_value(c_ctx, c_name, c_val, c_type)),
                3 => c!(stats_time_start(c_ctx, c_name)),
                4 => c!(stats_time_end(c_ctx, c_name)),
                5 => c!(stats_event(c_ctx, c_name)),
                6 => c!(dt_stats_register_thread(c_ctx, c_name, c_type)),
                7 => c!(stats_register_thread_cputime(c_ctx, c_name)),
                _ => c!(stats_unregister_thread(c_ctx, c_name)),
            },
            |h, slot| {
                let base = slot.as_mut().unwrap();
                match op {
                    0 => port::stats_value(h, base, ctx, name, val),
                    1 => port::stats_size_value(h, base, ctx, name, val),
                    2 => port::static_value(h, base, ctx, name, val, val_type),
                    3 => port::stats_time_start(h, base, ctx, name),
                    4 => port::stats_time_end(h, base, ctx, name),
                    5 => port::stats_event(h, base, ctx, name),
                    6 => port::register_thread(h, base, ctx, name, val_type),
                    7 => port::stats_register_thread_cputime(h, base, ctx, name),
                    _ => port::stats_unregister_thread(h, base, ctx, name),
                }
            },
        );
    }
}

/// Runs `call` with this `op` on any state.
fn calls(function: &str, seed: u64, op: usize) {
    run(function, seed, WORLDS, |rng| {
        let mut w = World::new(rng);
        w.call(rng, op);
    });
}

#[test]
fn stats_global() {
    run("stats_global_init, stats_destroy", 110, WORLDS, |rng| {
        let mut w = World::empty(rng);
        w.both(
            &[],
            |w| {
                c!(ta_free(w.global));
                w.global = null_mut();
            },
            port::stats_global_free,
        );
        assert_eq!(w.slot, None);
    });
}

#[test]
fn stats_ctx() {
    run("stats_ctx_create, stats_ctx_destroy", 111, WORLDS, |rng| {
        let mut w = World::new(rng);
        for _ in 0..rng.below(6) {
            let ctxs = &w.slot.as_ref().unwrap().list;
            if ctxs.is_empty() || rng.chance(2) {
                w.create(&name(rng));
            } else {
                let ctx = rng.pick(ctxs);
                w.free(ctx);
            }
        }
    });
}

#[test]
fn stats_values() {
    calls("stats_value", 112, 0);
    calls("stats_size_value", 113, 1);
    calls("static_value", 114, 2);
    calls("stats_event", 115, 5);
}

#[test]
fn stats_time() {
    calls("stats_time_start", 116, 3);
    calls("stats_time_end", 117, 4);
}

#[test]
fn stats_threads() {
    calls("register_thread", 118, 6);
    calls("stats_register_thread_cputime", 119, 7);
    calls("stats_unregister_thread", 120, 8);
}

#[test]
fn stats_global_query() {
    run("stats_global_query", 121, WORLDS, |rng| {
        let mut w = World::new(rng);
        w.query(rng);
        w.query(rng);
    });
}

#[test]
fn stats_sequences() {
    run("stats.c, calls in a row", 122, WORLDS / 4, |rng| {
        let mut w = World::new(rng);
        for _ in 0..rng.below(30) {
            match rng.below(14) {
                10 | 11 => w.query(rng),
                12 if w.slot.as_ref().unwrap().list.len() > 1 => {
                    let ctx = w.some_ctx(rng);
                    w.free(ctx);
                }
                12 | 13 => w.create(&name(rng)),
                op => w.call(rng, op.min(8)),
            }
        }
    });
}

#[test]
fn stats_entries() {
    run("find_entry", 123, WORLDS, |rng| {
        let mut w = World::new(rng);
        let ctx = w.some_ctx(rng);
        let name = w.some_name(rng, ctx);
        let c_index = c!(dt_stats_find_entry(w.c_ctxs[ctx.id], name.as_ptr().cast()));
        let p = port::find_entry(w.slot.as_mut().unwrap(), ctx, &name);
        assert_eq!((ctx, c_index), (p.ctx, p.index as c_int));
        w.same();
    });
    run("cmp_entry", 124, WORLDS, |rng| {
        let mut w = World::new(rng);
        let mut entry = || {
            let ctx = w.some_ctx(rng);
            w.raw_entry(rng, ctx);
            let entries = &w.slot.as_ref().unwrap().ctxs[ctx.id];
            StatEntryPtr {
                ctx,
                index: rng.below(entries.as_ref().unwrap().entries.len()),
            }
        };
        let (a, b) = (entry(), entry());
        let c_sign = c!(dt_stats_cmp_entry(
            w.c_ctxs[a.ctx.id],
            a.index as c_int,
            w.c_ctxs[b.ctx.id],
            b.index as c_int
        ));
        let sign = port::cmp_entry(w.slot.as_ref().unwrap(), a, b);
        // C fixes only the sign of what `strcmp` returns.
        assert_eq!(c_sign.signum(), sign.signum());
    });
    run("add_stat", 125, WORLDS, |rng| {
        let mut w = World::empty(rng);
        // Long enough for `name/suffix` to be cut.
        w.create(&cstring(&input::text(rng, 90)));
        let ctx = w.some_ctx(rng);
        w.raw_entry(rng, ctx);
        let mut text = |len| (!rng.chance(3)).then(|| cstring(&input::text(rng, len)));
        let (suffix, text) = (text(90), text(10));
        let count = rng.below(3);
        let num_val = value(rng);
        let ptr = |s: &Option<Vec<u8>>| s.as_ref().map_or(null(), |s| s.as_ptr().cast::<c_char>());
        let mut len = 0;
        let data = c!(dt_stats_add_stat(
            w.c_ctxs[ctx.id],
            0,
            count as c_int,
            ptr(&suffix),
            f64::from_bits(num_val),
            ptr(&text).cast_mut(),
            &raw mut len
        ));
        let mut out = MpvNode::None;
        node_init(&mut out, MPV_FORMAT_NODE_ARRAY, None);
        for _ in 0..count {
            node_array_add(&mut out, MPV_FORMAT_NONE);
        }
        let base = w.slot.as_ref().unwrap();
        let e = &base.ctxs[ctx.id].as_ref().unwrap().entries[0];
        port::add_stat(&mut out, e, suffix.as_deref(), num_val, text.as_deref());
        assert_eq!(take_malloced(data, len), to_wire(&out), "{e:?} {suffix:?}");
    });
}

/// Calls what `op` names in `dt_stats_dies`, and says whether it panicked.
fn panics(w: &mut World, op: c_int, ctx: StatsCtxPtr, name: &[u8]) -> bool {
    let h = &mut ScriptHost::default();
    let slot = &mut w.slot;
    let call = AssertUnwindSafe(|| match op {
        0 => port::stats_global_init(h, slot, MpvGlobal { id: 0 }),
        1 => port::stats_destroy(h, slot.as_ref().unwrap()),
        2 => port::stats_value(h, slot.as_mut().unwrap(), ctx, name, 0),
        3 => _ = port::stats_ctx_create(h, &mut None, name),
        _ => port::stats_global_query(h, &mut None, &mut MpvNode::None),
    });
    catch_unwind(call).is_err()
}

#[test]
fn stats_asserts() {
    run("stats.c where it aborts", 126, 300, |rng| {
        let mut w = World::new(rng);
        let op = rng.below(5) as c_int;
        let ctx = w.some_ctx(rng);
        let name = if rng.chance(3) {
            w.some_name(rng, ctx)
        } else {
            cstring(&vec![b'n'; 30 + rng.below(4)])
        };
        if op == 1 && rng.chance(2) {
            for ctx in w.slot.as_ref().unwrap().list.clone() {
                w.free(ctx);
            }
        }
        let aborts = c!(dt_stats_dies(
            op,
            w.global,
            w.c_ctxs[ctx.id],
            name.as_ptr().cast()
        ));
        assert_eq!(aborts, panics(&mut w, op, ctx, &name), "{op} {name:?}");
    });
}

/// The clock of [`RealHost`] is the one that the C reads.
#[test]
fn real_thread_cpu_time() {
    let mut h = RealHost;
    let me = h.mp_thread_current_id();
    run("mp_thread_cpu_time_ns", 128, WORLDS, |_| {
        let before = c!(dt_thread_cpu_time_ns());
        let port = h.mp_thread_cpu_time_ns(me);
        let after = c!(dt_thread_cpu_time_ns());
        assert!(before > 0 && before <= port && port <= after);
    });
    // The clock of another thread, while it runs and after it ended.
    let (send, receive) = std::sync::mpsc::channel();
    let (stop, stopped) = std::sync::mpsc::channel::<()>();
    let thread = std::thread::spawn(move || {
        send.send(RealHost.mp_thread_current_id()).unwrap();
        stopped.recv().unwrap_err();
    });
    let other = receive.recv().unwrap();
    assert_ne!(other, me);
    assert!(h.mp_thread_cpu_time_ns(other) > 0);
    drop(stop);
    thread.join().unwrap();
    for gone in [u64::MAX, 0] {
        assert_eq!(h.mp_thread_cpu_time_ns(MpThreadId { id: gone }), -1);
    }
}

/// The lock of [`RealHost`] keeps other threads out, and like the lock of
/// the C it does nothing where the wrong thread uses it.
#[test]
fn real_mutex() {
    static INSIDE: AtomicBool = AtomicBool::new(false);
    let mut h = RealHost;
    let lock = h.mp_mutex_init();
    assert_ne!(lock, h.mp_mutex_init());
    let threads = [(); 4].map(|()| {
        std::thread::spawn(move || {
            let mut h = RealHost;
            for _ in 0..1000 {
                h.mp_mutex_lock(lock);
                assert!(!INSIDE.swap(true, Ordering::SeqCst));
                std::thread::yield_now();
                INSIDE.store(false, Ordering::SeqCst);
                h.mp_mutex_unlock(lock);
            }
        })
    });
    for thread in threads {
        thread.join().unwrap();
    }

    h.mp_mutex_lock(lock);
    // Where the thread has the lock: an error that mpv drops.
    h.mp_mutex_lock(lock);
    let other = std::thread::spawn(move || {
        RealHost.mp_mutex_unlock(lock);
        RealHost.mp_mutex_destroy(lock);
        INSIDE.store(true, Ordering::SeqCst);
        RealHost.mp_mutex_lock(lock);
        assert!(!INSIDE.load(Ordering::SeqCst));
        RealHost.mp_mutex_unlock(lock);
    });
    while !INSIDE.load(Ordering::SeqCst) {
        std::thread::yield_now();
    }
    std::thread::sleep(std::time::Duration::from_millis(20));
    INSIDE.store(false, Ordering::SeqCst);
    h.mp_mutex_unlock(lock);
    other.join().unwrap();
    h.mp_mutex_destroy(lock);
}

/// The port with the clocks and the lock of the program.
#[test]
fn real_stats() {
    let h = &mut RealHost;
    let mut slot = None;
    port::stats_global_init(h, &mut slot, MpvGlobal { id: 1 });
    let ctx = port::stats_ctx_create(h, &mut slot, b"main");
    let mut out = MpvNode::None;
    port::stats_global_query(h, &mut slot, &mut out);
    let base = slot.as_mut().unwrap();
    port::stats_time_start(h, base, ctx, b"work");
    port::stats_time_end(h, base, ctx, b"work");
    let entry = &base.ctxs[ctx.id].as_ref().unwrap().entries[0];
    assert!(entry.val_th > 0 && entry.val_rt > 0, "{entry:?}");
    port::stats_ctx_free(h, base, ctx);
    port::stats_global_free(h, &mut slot);
}

#[test]
fn format_file_size() {
    run("format_file_size", 127, N, |rng| {
        let size = match rng.below(4) {
            0 => (1_i64 << (10 * (1 + rng.below(6)))) + rng.below(5) as i64 - 2,
            1 => rng.next_u64() as i64,
            2 => rng.pick(&[0, -1, i64::MIN, i64::MAX]),
            _ => (rng.next_u64() >> (1 + rng.below(63))) as i64,
        };
        let text = c!(format_file_size(size));
        assert_eq!(
            opt_cstr(text),
            Some(m_option::format_file_size(size)),
            "{size}"
        );
        c!(ta_free(text.cast()));
    });
}
