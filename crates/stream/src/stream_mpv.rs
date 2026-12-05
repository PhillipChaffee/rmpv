//! Port of `stream/stream_mpv.c`.

use crate::backend::{GetProtocolsFn, Open2Fn, OpenFn, StreamInfo};
use crate::stream::{STREAM_OK, STREAM_ORIGIN_NET, Stream};

/// `open_mpv`.
pub fn open_mpv(st: &mut Stream) -> i32 {
    st.demuxer = Some(b"mpv".to_vec());

    STREAM_OK
}

/// `stream_info_mpv`.
#[must_use]
pub fn stream_info_mpv() -> StreamInfo {
    let mut protocols = Vec::new();
    protocols.push(b"mpv".to_vec());
    StreamInfo {
        name: b"mpv".to_vec(),
        open: OpenFn::MpvOpenMpv,
        open2: Open2Fn::Null,
        protocols: Some(protocols),
        get_protocols: GetProtocolsFn::Null,
        can_write: false,
        local_fs: false,
        stream_origin: STREAM_ORIGIN_NET,
    }
}
