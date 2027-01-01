//! Port of `common/stats.c`: the numbers that the stats page shows.
//!
//! [`StatsBase`] is the `struct stats_base`, with every `struct stats_ctx`
//! of it in a table; [`StatsCtxPtr`] and [`StatEntryPtr`] are the pointers
//! into it. The functions that take a `struct stats_ctx *` in C take the
//! base, which the C reads from `ctx->base`, and then the number of the
//! context.
//!
//! `&mut StatsBase` is the whole state, so two threads that use one base
//! need a lock around it. The port still takes the C's lock through the
//! host, at the same places, because the lock is a call that the C makes.

use rmpv_misc::bstr::{bstr_xappend_asprintf, bstrdup0};
use rmpv_misc::clib::{strcmp, strlen};
use rmpv_misc::cprintf::CArg;
use rmpv_misc::node::{
    MPV_FORMAT_NODE_ARRAY, MPV_FORMAT_NODE_MAP, MpvNode, node_array_add, node_init,
    node_map_add_double, node_map_add_string,
};

use crate::cdouble::{
    double_add, double_div, double_from_i64, double_lt, double_mul, double_to_i64,
};
use crate::clib::{Compar, qsort};
use crate::common::mp_tprintf_buf;
use crate::global::MpvGlobal;
use crate::host::Host;
use crate::m_option::format_file_size;
use crate::msg::MSGL_STATS;

/// `0.0`.
const ZERO: u64 = 0;
/// `1.0`.
const ONE: u64 = 0x3ff0_0000_0000_0000;
/// `100.0`.
const HUNDRED: u64 = 0x4059_0000_0000_0000;
/// `2000.0`.
const TWO_THOUSAND: u64 = 0x409f_4000_0000_0000;
/// `(double)1000000`.
const MILLION: u64 = 0x412e_8480_0000_0000;

/// The size of `name` of a `struct stat_entry`.
const NAME_SIZE: usize = 32;
/// The size of the buffer of each `mp_tprintf`.
const TEXT_SIZE: usize = 80;

/// `mp_mutex *`: the number of a lock of the host.
#[derive(Clone, Copy)]
#[cfg_attr(not(aeneas), derive(Debug, PartialEq, Eq))]
pub struct MpMutex {
    /// The number.
    pub id: u64,
}

/// `mp_thread_id`: the number of a thread of the host.
#[derive(Clone, Copy)]
#[cfg_attr(not(aeneas), derive(Debug, PartialEq, Eq))]
pub struct MpThreadId {
    /// The number. 0 is the C's zeroed field, and no thread.
    pub id: u64,
}

/// `struct stats_ctx *`: the number of a context in
/// [`StatsBase::ctxs`].
#[derive(Clone, Copy)]
#[cfg_attr(not(aeneas), derive(Debug, PartialEq, Eq))]
pub struct StatsCtxPtr {
    /// The number.
    pub id: usize,
}

/// `struct stat_entry *`: an entry by its context and its place there. The
/// C never removes an entry from a context, so the place stays the same.
#[derive(Clone, Copy)]
#[cfg_attr(not(aeneas), derive(Debug, PartialEq, Eq))]
pub struct StatEntryPtr {
    /// The context.
    pub ctx: StatsCtxPtr,
    /// The place in [`StatsCtx::entries`].
    pub index: usize,
}

/// `struct stats_base`.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct StatsBase {
    /// `global`.
    pub global: MpvGlobal,
    /// `active`: whether anything asked for the numbers yet.
    pub active: bool,
    /// `lock`.
    pub lock: MpMutex,
    /// `list`: the linked list of the contexts, from head to tail.
    pub list: Vec<StatsCtxPtr>,
    /// `entries`, with `num_entries` as its length: the entries of all
    /// contexts, sorted. Empty if it has to be made again.
    pub entries: Vec<StatEntryPtr>,
    /// `last_time`, in nanoseconds.
    pub last_time: i64,
    /// Every context made for this base, by its number. `None` is one that
    /// was freed.
    pub ctxs: Vec<Option<StatsCtx>>,
}

/// `struct stats_ctx`. `list` is the order of [`StatsBase::list`].
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct StatsCtx {
    /// `prefix`.
    pub prefix: Vec<u8>,
    /// `entries`, with `num_entries` as its length.
    pub entries: Vec<StatEntry>,
}

/// `enum val_type`.
#[derive(Clone, Copy)]
#[cfg_attr(not(aeneas), derive(Debug, PartialEq, Eq))]
pub enum StatValType {
    /// `VAL_UNSET`.
    Unset,
    /// `VAL_STATIC`.
    Static,
    /// `VAL_STATIC_SIZE`.
    StaticSize,
    /// `VAL_INC`.
    Inc,
    /// `VAL_TIME`.
    Time,
    /// `VAL_THREAD_CPU_TIME`.
    ThreadCpuTime,
}

/// `struct stat_entry`.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct StatEntry {
    /// `name`, without its NUL. At most 31 bytes.
    pub name: Vec<u8>,
    /// `full_name`: the prefix of the context, a `/` and the name.
    pub full_name: Vec<u8>,
    /// `type`.
    pub val_type: StatValType,
    /// `val_d`, as the bit pattern of the `double`.
    pub val_d: u64,
    /// `val_rt`.
    pub val_rt: i64,
    /// `val_th`.
    pub val_th: i64,
    /// `time_start_ns`.
    pub time_start_ns: i64,
    /// `cpu_start_ns`.
    pub cpu_start_ns: i64,
    /// `thread_id`.
    pub thread_id: MpThreadId,
}

/// `*ctx`.
fn ctx_ref(base: &StatsBase, ctx: StatsCtxPtr) -> &StatsCtx {
    match &base.ctxs[ctx.id] {
        Some(c) => c,
        None => unreachable!("a context that was freed"),
    }
}

/// `*ctx`, to change it.
fn ctx_mut(base: &mut StatsBase, ctx: StatsCtxPtr) -> &mut StatsCtx {
    match &mut base.ctxs[ctx.id] {
        Some(c) => c,
        None => unreachable!("a context that was freed"),
    }
}

/// `*e`.
fn entry_ref(base: &StatsBase, e: StatEntryPtr) -> &StatEntry {
    &ctx_ref(base, e.ctx).entries[e.index]
}

/// `*e`, to change it.
fn entry_mut(base: &mut StatsBase, e: StatEntryPtr) -> &mut StatEntry {
    &mut ctx_mut(base, e.ctx).entries[e.index]
}

/// `global->stats`, which is not NULL.
fn base_mut(slot: &mut Option<StatsBase>) -> &mut StatsBase {
    match slot {
        Some(base) => base,
        None => unreachable!("the C fails mp_assert(stats)"),
    }
}

/// `MP_TIME_NS_TO_MS(ns)`.
fn ns_to_ms(ns: i64) -> u64 {
    double_div(double_from_i64(ns), MILLION)
}

/// `stats_destroy`: what `talloc_free(global->stats)` runs first.
///
/// # Panics
///
/// If a context is left, where the C fails `mp_assert`.
pub fn stats_destroy<H: Host>(h: &mut H, base: &StatsBase) {
    assert!(base.list.is_empty());

    h.mp_mutex_destroy(base.lock);
}

/// `talloc_free(global->stats)`, which the C leaves to the free of the
/// global. `slot` is `global->stats`.
///
/// # Panics
///
/// As [`stats_destroy`].
pub fn stats_global_free<H: Host>(h: &mut H, slot: &mut Option<StatsBase>) {
    if let Some(base) = slot {
        stats_destroy(h, base);
    }
    *slot = None;
}

/// `stats_global_init`. `slot` is `global->stats`.
///
/// # Panics
///
/// If it is set already, where the C fails `mp_assert`.
pub fn stats_global_init<H: Host>(h: &mut H, slot: &mut Option<StatsBase>, global: MpvGlobal) {
    assert!(slot.is_none());
    let lock = h.mp_mutex_init();
    *slot = Some(StatsBase {
        global,
        active: false,
        lock,
        list: Vec::new(),
        entries: Vec::new(),
        last_time: 0,
        ctxs: Vec::new(),
    });
}

/// `mp_tprintf(80, ...)`: cuts the text to 79 bytes.
fn tprintf_80(format: &[u8], args: &[CArg<'_>]) -> Vec<u8> {
    let mut buf = [0; TEXT_SIZE];
    let _ = mp_tprintf_buf(&mut buf, TEXT_SIZE, format, args);
    bstrdup0(&buf)
}

/// The entry that `node_array_add` returned the index of.
fn array_entry(list: &mut MpvNode, index: usize) -> &mut MpvNode {
    match list {
        MpvNode::NodeArray(nodes) => &mut nodes.values[index],
        _ => unreachable!("node_array_add took it as an array"),
    }
}

/// `add_stat`.
///
/// # Panics
///
/// If `list` is not an array, where the C fails `mp_assert`.
pub fn add_stat(
    list: &mut MpvNode,
    e: &StatEntry,
    suffix: Option<&[u8]>,
    num_val: u64,
    text: Option<&[u8]>,
) {
    let index = node_array_add(list, MPV_FORMAT_NODE_MAP);
    let ne = array_entry(list, index);

    match suffix {
        Some(suffix) => {
            let args = [CArg::Str(Some(&e.full_name)), CArg::Str(Some(suffix))];
            let name = tprintf_80(b"%s/%s", &args);
            node_map_add_string(ne, b"name", &name);
        }
        None => node_map_add_string(ne, b"name", &e.full_name),
    }
    node_map_add_double(ne, b"value", num_val);
    if let Some(text) = text {
        node_map_add_string(ne, b"text", text);
    }
}

/// `cmp_entry`.
#[must_use]
pub fn cmp_entry(base: &StatsBase, e1: StatEntryPtr, e2: StatEntryPtr) -> i32 {
    strcmp(
        &entry_ref(base, e1).full_name,
        &entry_ref(base, e2).full_name,
    )
}

impl Compar<StatEntryPtr> for StatsBase {
    fn compar(&self, a: StatEntryPtr, b: StatEntryPtr) -> i32 {
        cmp_entry(self, a, b)
    }
}

/// The block of `stats_global_query` that makes `entries` again. Two
/// entries of one name stay in the order of their contexts, because the
/// `qsort` of glibc is a merge sort.
fn collect_entries(base: &mut StatsBase) {
    let mut entries = Vec::new();
    let mut c = 0;
    while c < base.list.len() {
        let ctx = base.list[c];
        let num_entries = ctx_ref(base, ctx).entries.len();
        let mut n = 0;
        while n < num_entries {
            entries.push(StatEntryPtr { ctx, index: n });
            n += 1;
        }
        c += 1;
    }
    qsort(&mut entries, base);
    base.entries = entries;
}

/// `FMT_T(e, t)` of `stats_global_query`.
fn fmt_t(e: u64, t: u64) -> Vec<u8> {
    if double_lt(ZERO, t) {
        let percent = double_mul(double_div(e, t), HUNDRED);
        tprintf_80(
            b"%.3f ms (%.2f%%)",
            &[CArg::Double(e), CArg::Double(percent)],
        )
    } else {
        tprintf_80(b"%.3f ms", &[CArg::Double(e)])
    }
}

/// The block of `stats_global_query` that resets every entry, if the last
/// query was long ago.
fn reset_entries(base: &mut StatsBase) {
    let mut n = 0;
    while n < base.entries.len() {
        let p = base.entries[n];
        let e = entry_mut(base, p);
        e.time_start_ns = 0;
        e.cpu_start_ns = 0;
        e.val_th = 0;
        e.val_rt = 0;
        match e.val_type {
            StatValType::ThreadCpuTime => {}
            _ => e.val_type = StatValType::Unset,
        }
        n += 1;
    }
}

/// The block of `stats_global_query` for `last_time`. Returns `t_ms`, the
/// time since the last query, or 0 on the first one.
fn poll_time(base: &mut StatsBase, out: &mut MpvNode, now: i64) -> u64 {
    if base.last_time == 0 {
        return ZERO;
    }
    let t_ms = ns_to_ms(now.wrapping_sub(base.last_time));
    let index = node_array_add(out, MPV_FORMAT_NODE_MAP);
    let ne = array_entry(out, index);
    node_map_add_string(ne, b"name", b"poll-time");
    node_map_add_double(ne, b"value", t_ms);
    let text = fmt_t(t_ms, ZERO);
    node_map_add_string(ne, b"text", &text);

    if double_lt(TWO_THOUSAND, t_ms) {
        reset_entries(base);
    }
    t_ms
}

/// `case VAL_TIME` of `stats_global_query`.
fn query_time<H: Host>(h: &mut H, e: &mut StatEntry, out: &mut MpvNode, now: i64, t_ms: u64) {
    if e.time_start_ns != 0 {
        e.val_rt = e.val_rt.wrapping_add(now.wrapping_sub(e.time_start_ns));
        e.time_start_ns = now;
        let t = h.mp_thread_cpu_time_ns(e.thread_id);
        e.val_th = e.val_th.wrapping_add(t.wrapping_sub(e.cpu_start_ns));
        e.cpu_start_ns = t;
    }
    let t_cpu = ns_to_ms(e.val_th);
    if e.cpu_start_ns >= 0 {
        let text = fmt_t(t_cpu, t_ms);
        add_stat(out, e, Some(b"cpu"), t_cpu, Some(&text));
    }
    let t_rt = ns_to_ms(e.val_rt);
    let text = fmt_t(t_rt, t_ms);
    add_stat(out, e, Some(b"time"), t_rt, Some(&text));
    e.val_th = 0;
    e.val_rt = 0;
}

/// `case VAL_THREAD_CPU_TIME` of `stats_global_query`.
fn query_thread<H: Host>(h: &mut H, e: &mut StatEntry, out: &mut MpvNode, t_ms: u64) {
    let t = h.mp_thread_cpu_time_ns(e.thread_id);
    if e.cpu_start_ns == 0 {
        e.cpu_start_ns = t;
    }
    let t_msec = ns_to_ms(t.wrapping_sub(e.cpu_start_ns));
    if e.cpu_start_ns >= 0 {
        let text = fmt_t(t_msec, t_ms);
        add_stat(out, e, None, t_msec, Some(&text));
    }
    e.cpu_start_ns = t;
}

/// The `switch` of `stats_global_query`.
fn query_entry<H: Host>(h: &mut H, e: &mut StatEntry, out: &mut MpvNode, now: i64, t_ms: u64) {
    match e.val_type {
        StatValType::Static => add_stat(out, e, None, e.val_d, None),
        StatValType::StaticSize => {
            let s = format_file_size(double_to_i64(e.val_d));
            add_stat(out, e, None, e.val_d, Some(&s));
        }
        StatValType::Inc => {
            add_stat(out, e, None, e.val_d, None);
            e.val_d = ZERO;
        }
        StatValType::Time => query_time(h, e, out, now, t_ms),
        StatValType::ThreadCpuTime => query_thread(h, e, out, t_ms),
        StatValType::Unset => {}
    }
}

/// `stats_global_query`. `slot` is `global->stats`.
///
/// # Panics
///
/// If it is NULL, where the C fails `mp_assert`.
pub fn stats_global_query<H: Host>(h: &mut H, slot: &mut Option<StatsBase>, out: &mut MpvNode) {
    let base = base_mut(slot);

    h.mp_mutex_lock(base.lock);

    base.active = true;

    if base.entries.is_empty() {
        collect_entries(base);
    }

    node_init(out, MPV_FORMAT_NODE_ARRAY, None);

    let now = h.mp_time_ns();
    let t_ms = poll_time(base, out, now);
    base.last_time = now;

    let mut n = 0;
    while n < base.entries.len() {
        let p = base.entries[n];
        query_entry(h, entry_mut(base, p), out, now, t_ms);
        n += 1;
    }

    h.mp_mutex_unlock(base.lock);
}

/// `LL_REMOVE(list, &base->list, ctx)`.
fn list_remove(base: &mut StatsBase, ctx: StatsCtxPtr) {
    let mut list = Vec::new();
    let mut n = 0;
    while n < base.list.len() {
        let other = base.list[n];
        if other.id != ctx.id {
            list.push(other);
        }
        n += 1;
    }
    base.list = list;
}

/// `stats_ctx_destroy`: what `talloc_free(ctx)` runs first.
pub fn stats_ctx_destroy<H: Host>(h: &mut H, base: &mut StatsBase, ctx: StatsCtxPtr) {
    h.mp_mutex_lock(base.lock);
    list_remove(base, ctx);
    base.entries = Vec::new();
    h.mp_mutex_unlock(base.lock);
}

/// `talloc_free(ctx)`, which the C leaves to the caller of
/// `stats_ctx_create` or to its `ta_parent`.
pub fn stats_ctx_free<H: Host>(h: &mut H, base: &mut StatsBase, ctx: StatsCtxPtr) {
    stats_ctx_destroy(h, base, ctx);
    base.ctxs[ctx.id] = None;
}

/// `stats_ctx_create`, without `ta_parent`: the caller calls
/// [`stats_ctx_free`]. `slot` is `global->stats`.
///
/// # Panics
///
/// If it is NULL, where the C fails `mp_assert`.
pub fn stats_ctx_create<H: Host>(
    h: &mut H,
    slot: &mut Option<StatsBase>,
    prefix: &[u8],
) -> StatsCtxPtr {
    let base = base_mut(slot);

    let ctx = StatsCtxPtr {
        id: base.ctxs.len(),
    };
    base.ctxs.push(Some(StatsCtx {
        prefix: bstrdup0(prefix),
        entries: Vec::new(),
    }));

    h.mp_mutex_lock(base.lock);
    base.list.push(ctx);
    base.entries = Vec::new();
    h.mp_mutex_unlock(base.lock);

    ctx
}

/// The loop of `find_entry`: the place of the entry called `name`.
fn entry_index(ctx: &StatsCtx, name: &[u8]) -> Option<usize> {
    let mut n = 0;
    while n < ctx.entries.len() {
        if strcmp(&ctx.entries[n].name, name) == 0 {
            return Some(n);
        }
        n += 1;
    }
    None
}

/// `find_entry`: the entry of `ctx` called `name`, which it makes if there
/// is none.
///
/// # Panics
///
/// If the name of a new entry has more than 31 bytes, where the C fails
/// `mp_assert`.
pub fn find_entry(base: &mut StatsBase, ctx: StatsCtxPtr, name: &[u8]) -> StatEntryPtr {
    if let Some(index) = entry_index(ctx_ref(base, ctx), name) {
        return StatEntryPtr { ctx, index };
    }

    assert!(strlen(name) < NAME_SIZE);
    let name = bstrdup0(name);

    let c = ctx_mut(base, ctx);
    let mut full_name = Vec::new();
    let args = [CArg::Str(Some(&c.prefix)), CArg::Str(Some(&name))];
    let _ = bstr_xappend_asprintf(&mut full_name, b"%s/%s", &args);

    let index = c.entries.len();
    c.entries.push(StatEntry {
        name,
        full_name,
        val_type: StatValType::Unset,
        val_d: ZERO,
        val_rt: 0,
        val_th: 0,
        time_start_ns: 0,
        cpu_start_ns: 0,
        thread_id: MpThreadId { id: 0 },
    });
    base.entries = Vec::new();

    StatEntryPtr { ctx, index }
}

/// `static_value`. `val` is the bit pattern of the `double`.
///
/// # Panics
///
/// As [`find_entry`].
pub fn static_value<H: Host>(
    h: &mut H,
    base: &mut StatsBase,
    ctx: StatsCtxPtr,
    name: &[u8],
    val: u64,
    val_type: StatValType,
) {
    if !base.active {
        return;
    }
    h.mp_mutex_lock(base.lock);
    let p = find_entry(base, ctx, name);
    let e = entry_mut(base, p);
    e.val_d = val;
    e.val_type = val_type;
    h.mp_mutex_unlock(base.lock);
}

/// `stats_value`. `val` is the bit pattern of the `double`.
///
/// # Panics
///
/// As [`find_entry`].
pub fn stats_value<H: Host>(
    h: &mut H,
    base: &mut StatsBase,
    ctx: StatsCtxPtr,
    name: &[u8],
    val: u64,
) {
    static_value(h, base, ctx, name, val, StatValType::Static);
}

/// `stats_size_value`. `val` is the bit pattern of the `double`.
///
/// Where it does not fit an `int64_t`, C leaves the text that
/// `stats_global_query` makes of it undefined, and x86-64 and the port give
/// that of `INT64_MIN`.
///
/// # Panics
///
/// As [`find_entry`].
pub fn stats_size_value<H: Host>(
    h: &mut H,
    base: &mut StatsBase,
    ctx: StatsCtxPtr,
    name: &[u8],
    val: u64,
) {
    static_value(h, base, ctx, name, val, StatValType::StaticSize);
}

/// `stats_time_start`.
///
/// # Panics
///
/// As [`find_entry`].
pub fn stats_time_start<H: Host>(h: &mut H, base: &mut StatsBase, ctx: StatsCtxPtr, name: &[u8]) {
    let log = h.global_log(base.global);
    h.mp_msg(log, MSGL_STATS, b"start %s", &[CArg::Str(Some(name))]);
    if !base.active {
        return;
    }
    h.mp_mutex_lock(base.lock);
    let p = find_entry(base, ctx, name);
    let thread_id = h.mp_thread_current_id();
    let cpu_start_ns = h.mp_thread_cpu_time_ns(thread_id);
    let time_start_ns = h.mp_time_ns();
    let e = entry_mut(base, p);
    e.val_type = StatValType::Time;
    e.thread_id = thread_id;
    e.cpu_start_ns = cpu_start_ns;
    e.time_start_ns = time_start_ns;
    h.mp_mutex_unlock(base.lock);
}

/// The block of `stats_time_end` for an entry whose time runs.
fn end_time<H: Host>(h: &mut H, e: &mut StatEntry) {
    let t = h.mp_thread_cpu_time_ns(e.thread_id);
    e.val_th = e.val_th.wrapping_add(t.wrapping_sub(e.cpu_start_ns));
    let now = h.mp_time_ns();
    e.val_rt = e.val_rt.wrapping_add(now.wrapping_sub(e.time_start_ns));
    e.time_start_ns = 0;
}

/// `stats_time_end`.
///
/// # Panics
///
/// As [`find_entry`].
pub fn stats_time_end<H: Host>(h: &mut H, base: &mut StatsBase, ctx: StatsCtxPtr, name: &[u8]) {
    let log = h.global_log(base.global);
    h.mp_msg(log, MSGL_STATS, b"end %s", &[CArg::Str(Some(name))]);
    if !base.active {
        return;
    }
    h.mp_mutex_lock(base.lock);
    let p = find_entry(base, ctx, name);
    let e = entry_mut(base, p);
    match e.val_type {
        StatValType::Time if e.time_start_ns != 0 => end_time(h, e),
        _ => {}
    }
    h.mp_mutex_unlock(base.lock);
}

/// `stats_event`.
///
/// # Panics
///
/// As [`find_entry`].
pub fn stats_event<H: Host>(h: &mut H, base: &mut StatsBase, ctx: StatsCtxPtr, name: &[u8]) {
    if !base.active {
        return;
    }
    h.mp_mutex_lock(base.lock);
    let p = find_entry(base, ctx, name);
    let e = entry_mut(base, p);
    e.val_d = double_add(e.val_d, ONE);
    e.val_type = StatValType::Inc;
    h.mp_mutex_unlock(base.lock);
}

/// `register_thread`.
///
/// # Panics
///
/// As [`find_entry`].
pub fn register_thread<H: Host>(
    h: &mut H,
    base: &mut StatsBase,
    ctx: StatsCtxPtr,
    name: &[u8],
    val_type: StatValType,
) {
    h.mp_mutex_lock(base.lock);
    let p = find_entry(base, ctx, name);
    let thread_id = h.mp_thread_current_id();
    let e = entry_mut(base, p);
    e.val_type = val_type;
    e.thread_id = thread_id;
    h.mp_mutex_unlock(base.lock);
}

/// `stats_register_thread_cputime`.
///
/// # Panics
///
/// As [`find_entry`].
pub fn stats_register_thread_cputime<H: Host>(
    h: &mut H,
    base: &mut StatsBase,
    ctx: StatsCtxPtr,
    name: &[u8],
) {
    register_thread(h, base, ctx, name, StatValType::ThreadCpuTime);
}

/// `stats_unregister_thread`.
///
/// # Panics
///
/// As [`find_entry`].
pub fn stats_unregister_thread<H: Host>(
    h: &mut H,
    base: &mut StatsBase,
    ctx: StatsCtxPtr,
    name: &[u8],
) {
    register_thread(h, base, ctx, name, StatValType::Unset);
}
