//! Shape B: a function pointer is an enum naming the function, `priv` is an
//! enum of the backends' private structs, and one dispatcher per callback
//! matches on the name. The stream type is concrete and recursive.

pub enum FillBufferFn {
    Null,
    Bstr,
    Slice,
    Concat,
}

pub enum Priv {
    Null,
    Bstr(Vec<u8>),
    Slice(Box<SlicePriv>),
    Concat(ConcatPriv),
}

pub struct SlicePriv {
    pub slice_start: i64,
    pub slice_max_end: i64,
    pub inner: Stream,
}

pub struct ConcatPriv {
    pub streams: Vec<Stream>,
    pub cur: i32,
}

pub struct Stream {
    pub fill_buffer: FillBufferFn,
    pub pos: i64,
    pub eof: i32,
    pub priv_: Priv,
    pub seekable: bool,
    pub total_unbuffered_read_bytes: u64,
    pub requested_buffer_size: i32,
    pub buf_start: u32,
    pub buf_cur: u32,
    pub buf_end: u32,
    pub buffer_mask: u32,
    pub buffer: Vec<u8>,
}

pub fn ring_copy(s: &Stream, dst: &mut [u8], len: i32, pos: i32) -> i32 {
    assert!(len >= 0);
    if (pos as u32) < s.buf_start || (pos as u32) > s.buf_end {
        return 0;
    }
    let mut copied: i32 = 0;
    let mut len = len;
    let mut pos = pos;
    let avail = s.buf_end.wrapping_sub(pos as u32);
    if avail < len as u32 {
        len = avail as i32;
    }
    if len != 0 && pos as u32 <= s.buffer_mask {
        let room = s.buffer_mask.wrapping_add(1).wrapping_sub(pos as u32);
        let copy = if (len as u32) < room { len } else { room as i32 };
        dst[..copy as usize].copy_from_slice(&s.buffer[pos as usize..pos as usize + copy as usize]);
        copied += copy;
        len -= copy;
        pos += copy;
    }
    if len != 0 {
        let from = (pos as u32 & s.buffer_mask) as usize;
        dst[copied as usize..copied as usize + len as usize]
            .copy_from_slice(&s.buffer[from..from + len as usize]);
        copied += len;
    }
    copied
}

pub fn bs_fill_buffer(s: &mut Stream, buffer: &mut [u8], len: i32) -> i32 {
    match &s.priv_ {
        Priv::Bstr(data) => {
            if s.pos < 0 || s.pos > data.len() as i64 {
                return 0;
            }
            let left = data.len() as i64 - s.pos;
            let len = if (len as i64) < left { len } else { left as i32 };
            let at = s.pos as usize;
            buffer[..len as usize].copy_from_slice(&data[at..at + len as usize]);
            len
        }
        _ => panic!(),
    }
}

pub fn slice_fill_buffer(s: &mut Stream, buffer: &mut [u8], len: i32) -> i32 {
    let pos = s.pos;
    match &mut s.priv_ {
        Priv::Slice(p) => {
            let mut len = len;
            if p.slice_max_end != 0 {
                if pos + p.slice_start >= p.slice_max_end {
                    return -1;
                }
                let left = p.slice_max_end - p.slice_start - pos;
                if left < len as i64 {
                    len = left as i32;
                }
            }
            stream_read_partial(&mut p.inner, buffer, len)
        }
        _ => panic!(),
    }
}

pub fn concat_fill_buffer(s: &mut Stream, buffer: &mut [u8], len: i32) -> i32 {
    let seekable = s.seekable;
    match &mut s.priv_ {
        Priv::Concat(p) => {
            let mut res = 0;
            let mut done = false;
            while !done {
                res = stream_read_partial(&mut p.streams[p.cur as usize], buffer, len);
                if res != 0 || p.cur as usize == p.streams.len() - 1 {
                    done = true;
                } else {
                    p.cur += 1;
                    if seekable {
                        p.streams[p.cur as usize].buf_cur = 0;
                    }
                }
            }
            res
        }
        _ => panic!(),
    }
}

pub fn call_fill_buffer(s: &mut Stream, buffer: &mut [u8], max_len: i32) -> i32 {
    match s.fill_buffer {
        FillBufferFn::Null => panic!(),
        FillBufferFn::Bstr => bs_fill_buffer(s, buffer, max_len),
        FillBufferFn::Slice => slice_fill_buffer(s, buffer, max_len),
        FillBufferFn::Concat => concat_fill_buffer(s, buffer, max_len),
    }
}

pub fn stream_read_unbuffered(s: &mut Stream, buf: &mut [u8], len: i32) -> i32 {
    assert!(len >= 0);
    if len <= 0 {
        return 0;
    }
    let mut res = 0;
    if !matches!(s.fill_buffer, FillBufferFn::Null) {
        res = call_fill_buffer(s, buf, len);
    }
    if res <= 0 {
        s.eof = 1;
        return 0;
    }
    assert!(res <= len);
    s.eof = 0;
    s.pos += res as i64;
    s.total_unbuffered_read_bytes = s.total_unbuffered_read_bytes.wrapping_add(res as u64);
    res
}

pub fn stream_resize_buffer(s: &mut Stream, keep: i32, new: i32) -> bool {
    assert!(keep as u32 >= s.buf_end.wrapping_sub(s.buf_cur));
    assert!(keep <= new);
    let mut new = if new > s.requested_buffer_size { new } else { s.requested_buffer_size };
    if new > 512 * 1024 * 1024 {
        new = 512 * 1024 * 1024;
    }
    assert!(keep <= new);
    if new as u32 == s.buffer_mask.wrapping_add(1) {
        return true;
    }
    let old_pos = s.buf_cur.wrapping_sub(s.buf_start) as i32;
    let old_used_len = s.buf_end.wrapping_sub(s.buf_start) as i32;
    let skip = if old_used_len > new { old_used_len - new } else { 0 };
    let mut nbuf = vec![0u8; new as usize];
    let mut new_len = 0;
    if !s.buffer.is_empty() {
        new_len = ring_copy(s, &mut nbuf, new, (s.buf_start as i32).wrapping_add(skip));
    }
    assert!(new_len == old_used_len - skip);
    s.buf_start = 0;
    s.buf_cur = (old_pos - skip) as u32;
    s.buf_end = new_len as u32;
    s.buffer = nbuf;
    s.buffer_mask = (new - 1) as u32;
    true
}

pub fn stream_read_more(s: &mut Stream, forward: i32) -> bool {
    assert!(forward >= 0);
    let forward_avail = s.buf_end.wrapping_sub(s.buf_cur) as i32;
    if forward_avail >= forward {
        return false;
    }
    let half = s.requested_buffer_size / 2;
    let forward = if forward > half { forward } else { half };
    let used = s.buf_cur.wrapping_sub(s.buf_start);
    let buf_old = if used < half as u32 { used as i32 } else { half };
    let want = buf_old + forward;
    let new_size = if (want as u32) > s.buffer_mask.wrapping_add(1) {
        want
    } else {
        s.buffer_mask.wrapping_add(1) as i32
    };
    if !stream_resize_buffer(s, buf_old + forward_avail, new_size) {
        return false;
    }
    let buf_alloc = s.buffer_mask.wrapping_add(1) as i32;
    let mut read = buf_alloc - (buf_old + forward_avail);
    let pos = (s.buf_end & s.buffer_mask) as i32;
    if buf_alloc - pos < read {
        read = buf_alloc - pos;
    }
    let mut buffer = core::mem::take(&mut s.buffer);
    read = stream_read_unbuffered(s, &mut buffer[pos as usize..(pos + read) as usize], read);
    s.buffer = buffer;
    s.buf_end = s.buf_end.wrapping_add(read as u32);
    if s.buf_end.wrapping_sub(s.buf_start) >= buf_alloc as u32 {
        s.buf_start = s.buf_end.wrapping_sub(buf_alloc as u32);
        if s.buf_start >= buf_alloc as u32 {
            s.buf_start = s.buf_start.wrapping_sub(buf_alloc as u32);
            s.buf_cur = s.buf_cur.wrapping_sub(buf_alloc as u32);
            s.buf_end = s.buf_end.wrapping_sub(buf_alloc as u32);
        }
    }
    if s.buf_cur < s.buf_end {
        s.eof = 0;
    }
    read != 0
}

pub fn stream_read_partial(s: &mut Stream, buf: &mut [u8], buf_size: i32) -> i32 {
    assert!(s.buf_cur <= s.buf_end);
    assert!(buf_size >= 0);
    if s.buf_cur == s.buf_end && buf_size > 0 {
        if buf_size as u32 > s.buffer_mask.wrapping_add(1) / 2 {
            return stream_read_unbuffered(s, buf, buf_size);
        }
        stream_read_more(s, 1);
    }
    let res = ring_copy(s, buf, buf_size, s.buf_cur as i32);
    s.buf_cur = s.buf_cur.wrapping_add(res as u32);
    res
}

pub fn stream_read(s: &mut Stream, mem: &mut [u8], total: i32) -> i32 {
    let mut len = total;
    let mut at = 0usize;
    let mut done = false;
    while !done && len > 0 {
        let read = stream_read_partial(s, &mut mem[at..], len);
        if read <= 0 {
            done = true;
        } else {
            at += read as usize;
            len -= read;
        }
    }
    total - len
}
