//! Port of `stream/stream_memory.c`.

use rmpv_misc::bstr::{bstr_decode_hex, bstr_eatstart0, bstr0, bstrdup};

use crate::backend::{GetProtocolsFn, Open2Fn, OpenFn, SpecialArg, StreamInfo, StreamInfoRef};
use crate::cancel::cancel_null;
use crate::global::{MpvGlobal, global_share};
use crate::host::Host;
use crate::msg::MSGL_FATAL;
use crate::stream::{
    STREAM_ERROR, STREAM_ORIGIN_DIRECT, STREAM_READ, STREAM_SILENT, Stream, StreamOpenArgs,
    stream_create_with_args,
};
use crate::stream_bstr::stream_bstr_open2;

/// `open2`.
///
/// # Panics
///
/// If `args.special_arg` is set and is not the data of a memory stream,
/// which the C would read as one.
pub fn open2<H: Host>(h: &mut H, st: &mut Stream, args: &mut StreamOpenArgs) -> i32 {
    let (use_hex, data) = bstr_eatstart0(bstr0(&st.url), b"hex://");
    let mut data = data;
    if !use_hex {
        let (_, rest) = bstr_eatstart0(data, b"memory://");
        data = rest;
    }

    let mut data = match &args.special_arg {
        SpecialArg::Null => bstrdup(data),
        SpecialArg::Bstr(arg) => bstrdup(arg),
        SpecialArg::Concat(_) => unreachable!("special_arg is not a bstr"),
    };

    if use_hex {
        match bstr_decode_hex(&data) {
            Some(decoded) => data = decoded,
            None => {
                h.mp_msg(&st.log, MSGL_FATAL, b"Invalid data.\n", &[]);
                return STREAM_ERROR;
            }
        }
    }

    stream_bstr_open2(st, args, data)
}

/// `stream_info_memory`.
#[must_use]
pub fn stream_info_memory() -> StreamInfo {
    let mut protocols = Vec::new();
    protocols.push(b"memory".to_vec());
    protocols.push(b"hex".to_vec());
    StreamInfo {
        name: b"memory".to_vec(),
        open: OpenFn::Null,
        open2: Open2Fn::MemoryOpen2,
        protocols: Some(protocols),
        get_protocols: GetProtocolsFn::Null,
        can_write: false,
        local_fs: false,
        stream_origin: 0,
    }
}

/// `stream_memory_open`. `data` holds at least `len` bytes; they are copied.
///
/// # Panics
///
/// As the C asserts and aborts: if `len` is negative, or the stream cannot
/// be created.
#[must_use]
pub fn stream_memory_open<H: Host>(h: &mut H, g: &MpvGlobal, data: &[u8], len: i32) -> Stream {
    assert!(len >= 0);

    let mut sargs = StreamOpenArgs {
        global: global_share(g),
        cancel: cancel_null(),
        url: b"memory://".to_vec(),
        flags: STREAM_READ | STREAM_SILENT | STREAM_ORIGIN_DIRECT,
        sinfo: Some(StreamInfoRef::Memory),
        special_arg: SpecialArg::Bstr(data[..len as usize].to_vec()),
    };

    let (_, s) = stream_create_with_args(h, &mut sargs);
    match s {
        Some(s) => s,
        None => unreachable!("out of memory"),
    }
}
