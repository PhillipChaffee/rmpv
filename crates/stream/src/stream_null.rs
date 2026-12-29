//! Port of `stream/stream_null.c`.

use crate::backend::{GetProtocolsFn, Open2Fn, OpenFn, StreamInfo};
use crate::stream::Stream;

/// `open_s`.
pub fn open_s(_stream: &mut Stream) -> i32 {
    1
}

/// `stream_info_null`.
#[must_use]
pub fn stream_info_null() -> StreamInfo {
    let mut protocols = Vec::new();
    protocols.push(b"null".to_vec());
    StreamInfo {
        name: b"null".to_vec(),
        open: OpenFn::NullOpenS,
        open2: Open2Fn::Null,
        protocols: Some(protocols),
        get_protocols: GetProtocolsFn::Null,
        can_write: true,
        local_fs: false,
        stream_origin: 0,
    }
}
