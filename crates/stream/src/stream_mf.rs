//! Port of `stream/stream_mf.c`.

use crate::backend::{GetProtocolsFn, Open2Fn, OpenFn, StreamInfo};
use crate::stream::{STREAM_OK, STREAM_ORIGIN_FS, Stream};

/// `mf_stream_open`.
pub fn mf_stream_open(st: &mut Stream) -> i32 {
    st.demuxer = Some(b"mf".to_vec());

    STREAM_OK
}

/// `stream_info_mf`.
#[must_use]
pub fn stream_info_mf() -> StreamInfo {
    let mut protocols = Vec::new();
    protocols.push(b"mf".to_vec());
    StreamInfo {
        name: b"mf".to_vec(),
        open: OpenFn::MfStreamOpen,
        open2: Open2Fn::Null,
        protocols: Some(protocols),
        get_protocols: GetProtocolsFn::Null,
        can_write: false,
        local_fs: false,
        stream_origin: STREAM_ORIGIN_FS,
    }
}
