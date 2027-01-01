//! What `recorder.c` calls in `demux/`, until that folder is ported.

use crate::demux::{DemuxPacket, DemuxPacketPool};
use crate::global::MpvGlobal;

/// Stand-in for `demux_packet_pool_get`: no pool.
#[must_use]
pub const fn demux_packet_pool_get(_global: MpvGlobal) -> DemuxPacketPool {
    DemuxPacketPool { id: 0 }
}

/// Stand-in for `demux_copy_packet`, which fails as without memory.
#[must_use]
pub const fn demux_copy_packet(_pool: DemuxPacketPool, _dp: &DemuxPacket) -> Option<DemuxPacket> {
    None
}

/// Stand-in for `talloc_free` of a packet.
pub const fn talloc_free_packet(_dp: &DemuxPacket) {}
