//! Port of `stream/stream_env.c`.

use rmpv_misc::bstr::{bstr_eatstart0, bstr0, bstrdup, bstrdup0};
use rmpv_misc::cprintf::CArg;

use crate::backend::{GetProtocolsFn, Open2Fn, OpenFn, StreamInfo};
use crate::host::Host;
use crate::msg::MSGL_FATAL;
use crate::stream::{STREAM_ERROR, STREAM_ORIGIN_DIRECT, Stream, StreamOpenArgs};
use crate::stream_bstr::stream_bstr_open2;

/// `open2`.
pub fn open2<H: Host>(h: &mut H, st: &mut Stream, args: &mut StreamOpenArgs) -> i32 {
    let (_, data) = bstr_eatstart0(bstr0(&st.url), b"env://");

    let name = bstrdup0(data);
    let val = h.getenv(&name);

    match val {
        None => {
            h.mp_msg(
                &st.log,
                MSGL_FATAL,
                b"Could not read from environment variable '%.*s'\n",
                &[CArg::Int(data.len() as i32), CArg::Str(Some(data))],
            );
            STREAM_ERROR
        }
        Some(val) => {
            let data = bstrdup(bstr0(&val));
            stream_bstr_open2(st, args, data)
        }
    }
}

/// `stream_info_env`.
#[must_use]
pub fn stream_info_env() -> StreamInfo {
    let mut protocols = Vec::new();
    protocols.push(b"env".to_vec());
    StreamInfo {
        name: b"env".to_vec(),
        open: OpenFn::Null,
        open2: Open2Fn::EnvOpen2,
        protocols: Some(protocols),
        get_protocols: GetProtocolsFn::Null,
        can_write: false,
        local_fs: false,
        stream_origin: STREAM_ORIGIN_DIRECT,
    }
}
