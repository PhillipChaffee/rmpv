//! Port of `stream/stream_avdevice.c`.

use crate::backend::{GetProtocolsFn, Open2Fn, OpenFn, StreamInfo};
use crate::stream::{STREAM_OK, STREAM_ORIGIN_UNSAFE, Stream};

/// `open_f`.
pub fn open_f(st: &mut Stream) -> i32 {
    st.demuxer = Some(b"lavf".to_vec());

    STREAM_OK
}

/// `stream_info_avdevice`.
#[must_use]
pub fn stream_info_avdevice() -> StreamInfo {
    let mut protocols = Vec::new();
    protocols.push(b"avdevice".to_vec());
    protocols.push(b"av".to_vec());
    StreamInfo {
        name: b"avdevice".to_vec(),
        open: OpenFn::AvdeviceOpenF,
        open2: Open2Fn::Null,
        protocols: Some(protocols),
        get_protocols: GetProtocolsFn::Null,
        can_write: false,
        local_fs: false,
        stream_origin: STREAM_ORIGIN_UNSAFE,
    }
}
