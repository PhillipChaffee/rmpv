//! Port of `stream/stream_edl.c`.

use crate::backend::{GetProtocolsFn, Open2Fn, OpenFn, StreamInfo};
use crate::stream::{STREAM_OK, STREAM_ORIGIN_FS, Stream};

/// `s_open`.
pub fn s_open(st: &mut Stream) -> i32 {
    st.demuxer = Some(b"edl".to_vec());

    STREAM_OK
}

/// `stream_info_edl`.
#[must_use]
pub fn stream_info_edl() -> StreamInfo {
    let mut protocols = Vec::new();
    protocols.push(b"edl".to_vec());
    StreamInfo {
        name: b"edl".to_vec(),
        open: OpenFn::EdlSOpen,
        open2: Open2Fn::Null,
        protocols: Some(protocols),
        get_protocols: GetProtocolsFn::Null,
        can_write: false,
        local_fs: false,
        stream_origin: STREAM_ORIGIN_FS,
    }
}
