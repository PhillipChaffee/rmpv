//! The part of `common/msg.c` about `struct mp_log_buffer`, the ring buffers
//! that clients and the thread of the log file read.

use rmpv_misc::bstr::{bstr0, bstrdup0};
use rmpv_misc::cprintf::CArg;

use super::{
    MP_LOG_BUFFER_MSGL_LOGFILE, MP_LOG_BUFFER_MSGL_TERM, MSGL_DEBUG, MSGL_FATAL, MSGL_STATUS,
    MpLog, MpLogBuffer, MpLogBufferEntry, MpLogBufferRef, MpLogBufferState, MpLogFields, MpLogRoot,
    WakeupCb, appendf, max, wakeup_log_file,
};
use crate::host::MsgHost;

/// `log_buffer_read`.
///
/// # Panics
///
/// Where the C fails `mp_assert`: without an entry. And where the slot of the
/// oldest entry holds none, which [`mp_msg_log_buffer_resize`] can cause in C.
pub fn log_buffer_read(buffer: &mut MpLogBufferState) -> MpLogBufferEntry {
    assert!(buffer.num_entries != 0);
    let res = core::mem::replace(&mut buffer.entries[buffer.entry0 as usize], None);
    buffer.entry0 = (buffer.entry0 + 1) % buffer.capacity;
    buffer.num_entries -= 1;
    written_slot(res)
}

/// The entry of a slot that the C reads without a check.
fn written_slot(slot: Option<MpLogBufferEntry>) -> MpLogBufferEntry {
    match slot {
        Some(entry) => entry,
        None => unreachable!(),
    }
}

/// `log_buffer_full`.
pub fn log_buffer_full<H: MsgHost>(h: &mut H, buffer: MpLogBuffer) -> bool {
    let state = h.buffer_lock(buffer);
    let full = state.num_entries == state.capacity;
    h.buffer_unlock(buffer, state);
    full
}

/// The level up to which `write_msg_to_buffers` puts messages in a buffer.
fn buffer_level(level: i32, terminal_level: i32) -> i32 {
    if level == MP_LOG_BUFFER_MSGL_TERM {
        return terminal_level;
    }
    if level == MP_LOG_BUFFER_MSGL_LOGFILE {
        return max(terminal_level, MSGL_DEBUG);
    }
    level
}

/// `write_msg_to_buffers`.
pub fn write_msg_to_buffers<H: MsgHost>(
    h: &mut H,
    root: &MpLogRoot,
    log: MpLog,
    lev: i32,
    text: &[u8],
) {
    let mut n = 0;
    while n < root.buffers.len() {
        let fields = &root.logs[log.id as usize];
        write_msg_to_buffer(h, root.buffers[n], fields, lev, text);
        n += 1;
    }
}

/// The body of the loop of [`write_msg_to_buffers`].
fn write_msg_to_buffer<H: MsgHost>(
    h: &mut H,
    buffer: MpLogBufferRef,
    log: &MpLogFields,
    lev: i32,
    text: &[u8],
) {
    let mut state = h.buffer_lock(buffer.buffer);
    let mut wakeup = false;
    if lev <= buffer_level(buffer.level, log.terminal_level) && lev != MSGL_STATUS {
        state = wait_for_room(h, buffer, state);
        push_entry(&mut state, &log.verbose_prefix, lev, text);
        wakeup = !state.silent;
    }
    h.buffer_unlock(buffer.buffer, state);
    if wakeup {
        call_wakeup_cb(h, buffer.wakeup_cb);
    }
}

/// The part of `write_msg_to_buffers` that waits for the thread of the log
/// file if that file's buffer is full. It returns at once if there is no
/// such thread, as for the early buffer. The buffer is unlocked meanwhile.
fn wait_for_room<H: MsgHost>(
    h: &mut H,
    buffer: MpLogBufferRef,
    state: MpLogBufferState,
) -> MpLogBufferState {
    if buffer.level != MP_LOG_BUFFER_MSGL_LOGFILE || state.num_entries != state.capacity {
        return state;
    }
    h.buffer_unlock(buffer.buffer, state);
    let mut active = h.log_file_lock();
    while active && log_buffer_full(h, buffer.buffer) {
        active = h.log_file_wakeup_wait(active);
    }
    h.log_file_unlock(active);
    h.buffer_lock(buffer.buffer)
}

/// The part of `write_msg_to_buffers` that stores the message, over the
/// oldest one if the buffer is full.
fn push_entry(buffer: &mut MpLogBufferState, prefix: &[u8], lev: i32, text: &[u8]) {
    if buffer.num_entries == buffer.capacity {
        let _ = log_buffer_read(buffer);
        buffer.dropped += 1;
    }
    let entry = MpLogBufferEntry {
        prefix: bstr0(prefix).to_vec(),
        level: lev,
        text: bstrdup0(text),
    };
    let pos = (buffer.entry0 + buffer.num_entries) % buffer.capacity;
    buffer.entries[pos as usize] = Some(entry);
    buffer.num_entries += 1;
}

/// `buffer->wakeup_cb(buffer->wakeup_cb_ctx)`, if it is not NULL.
fn call_wakeup_cb<H: MsgHost>(h: &mut H, cb: WakeupCb) {
    match cb {
        WakeupCb::Unset => {}
        WakeupCb::LogFile => wakeup_log_file(h),
        WakeupCb::Client(id) => h.wakeup_cb(id),
    }
}

/// `talloc_array` of `size` slots without an entry.
fn empty_slots(size: i32) -> Vec<Option<MpLogBufferEntry>> {
    let mut entries = Vec::new();
    let mut n = 0;
    while n < size {
        entries.push(None);
        n += 1;
    }
    entries
}

/// The index of `buffer` in `buffers`, or their number if it is not there.
fn buffer_index(buffers: &[MpLogBufferRef], buffer: MpLogBuffer) -> usize {
    let mut n = 0;
    while n < buffers.len() && buffers[n].buffer.id != buffer.id {
        n += 1;
    }
    n
}

/// `mp_msg_log_buffer_new`.
///
/// # Panics
///
/// Where the C fails `mp_assert`: with a `size` that is not positive.
pub fn mp_msg_log_buffer_new<H: MsgHost>(
    h: &mut H,
    size: i32,
    level: i32,
    wakeup_cb: WakeupCb,
) -> MpLogBuffer {
    let mut root = h.root_lock();
    if level == MP_LOG_BUFFER_MSGL_TERM {
        if let Some(buffer) = root.early_buffer {
            root.early_buffer = None;
            mp_msg_log_buffer_resize(h, buffer, size);
            let n = buffer_index(&root.buffers, buffer);
            root.buffers[n].wakeup_cb = wakeup_cb;
            h.root_unlock(root);
            return buffer;
        }
    }
    assert!(size > 0);
    let buffer = h.buffer_new(MpLogBufferState {
        entries: empty_slots(size),
        capacity: size,
        entry0: 0,
        num_entries: 0,
        dropped: 0,
        silent: false,
    });
    root.buffers.push(MpLogBufferRef {
        buffer,
        level,
        wakeup_cb,
    });
    h.root_reload_counter_add(1);
    h.root_unlock(root);
    buffer
}

/// `mp_msg_log_buffer_resize`.
///
/// Two things that the C does, and its comments do not say, are kept. A
/// buffer that gets smaller, or that wraps, comes out with the newest entry
/// first. And the C takes the entries from the slots `0..num_entries`, not
/// from `entry0` on: that is right only for a full buffer and one that
/// starts at slot 0. In other buffers it reads slots without an entry.
///
/// # Panics
///
/// Where the C fails `mp_assert`, with a `size` that is not positive, and
/// where it reads a slot that holds no entry.
pub fn mp_msg_log_buffer_resize<H: MsgHost>(h: &mut H, buffer: MpLogBuffer, size: i32) {
    let mut state = h.buffer_lock(buffer);
    assert!(size > 0);
    resize_state(&mut state, size);
    h.buffer_unlock(buffer, state);
}

/// What `mp_msg_log_buffer_resize` does with the lock held.
pub fn resize_state(buffer: &mut MpLogBufferState, size: i32) {
    if buffer.capacity < size && buffer.entry0 + buffer.num_entries <= buffer.capacity {
        let mut n = buffer.capacity;
        while n < size {
            buffer.entries.push(None);
            n += 1;
        }
    } else if buffer.capacity != size {
        rebuild_ring(buffer, size);
    }
    buffer.capacity = size;
}

/// The part of `mp_msg_log_buffer_resize` that makes a new array.
fn rebuild_ring(buffer: &mut MpLogBufferState, size: i32) {
    let mut entries = empty_slots(size);
    let mut num_entries = 0;
    let mut i = buffer.num_entries - 1;
    while i >= 0 {
        let entry = (buffer.entry0 + i) % buffer.num_entries;
        let res = core::mem::replace(&mut buffer.entries[entry as usize], None);
        let res = written_slot(res);
        if num_entries < size {
            entries[num_entries as usize] = Some(res);
            num_entries += 1;
        } else {
            buffer.dropped += 1;
        }
        i -= 1;
    }
    buffer.entries = entries;
    buffer.entry0 = 0;
    buffer.num_entries = num_entries;
}

/// `mp_msg_log_buffer_set_silent`.
pub fn mp_msg_log_buffer_set_silent<H: MsgHost>(h: &mut H, buffer: MpLogBuffer, silent: bool) {
    let mut state = h.buffer_lock(buffer);
    state.silent = silent;
    h.buffer_unlock(buffer, state);
}

/// `MP_TARRAY_REMOVE_AT(buffers, num_buffers, at)`.
fn remove_buffer(buffers: &[MpLogBufferRef], at: usize) -> Vec<MpLogBufferRef> {
    let mut kept = Vec::new();
    let mut n = 0;
    while n < buffers.len() {
        if n != at {
            kept.push(buffers[n]);
        }
        n += 1;
    }
    kept
}

/// `mp_msg_log_buffer_destroy`. `None` is a NULL `buffer`.
///
/// # Panics
///
/// Where the C reaches `MP_ASSERT_UNREACHABLE`: with a buffer that is not one
/// of the root's.
pub fn mp_msg_log_buffer_destroy<H: MsgHost>(h: &mut H, buffer: Option<MpLogBuffer>) {
    let buffer = match buffer {
        Some(b) => b,
        None => return,
    };
    let mut root = h.root_lock();
    let n = buffer_index(&root.buffers, buffer);
    assert!(n < root.buffers.len());
    root.buffers = remove_buffer(&root.buffers, n);
    let mut state = h.buffer_take(buffer);
    while state.num_entries != 0 {
        let _ = log_buffer_read(&mut state);
    }
    h.buffer_free(buffer);
    h.root_reload_counter_add(1);
    h.root_unlock(root);
}

/// `mp_msg_log_buffer_read`.
pub fn mp_msg_log_buffer_read<H: MsgHost>(
    h: &mut H,
    buffer: MpLogBuffer,
) -> Option<MpLogBufferEntry> {
    let mut state = h.buffer_lock(buffer);
    let res = read_state(&mut state);
    h.buffer_unlock(buffer, state);
    res
}

/// What `mp_msg_log_buffer_read` does with the lock held.
pub fn read_state(buffer: &mut MpLogBufferState) -> Option<MpLogBufferEntry> {
    if buffer.silent || buffer.num_entries == 0 {
        return None;
    }
    if buffer.dropped == 0 {
        return Some(log_buffer_read(buffer));
    }
    let mut text = Vec::new();
    appendf(
        &mut text,
        b"log message buffer overflow: %ld messages skipped\n",
        &[CArg::Long(buffer.dropped as i64)],
    );
    buffer.dropped = 0;
    Some(MpLogBufferEntry {
        prefix: b"overflow".to_vec(),
        level: MSGL_FATAL,
        text,
    })
}
