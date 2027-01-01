//! What `common/` calls of mpv's `audio/chmap.c` and
//! `audio/chmap_avchannel.c`: from the channel map of a track to the layout
//! of `FFmpeg`.

use crate::avutil::{AvChannelLayout, av_channel_layout_from_mask, av_channel_layout_unspec};

/// `MP_NUM_CHANNELS`.
pub const MP_NUM_CHANNELS: usize = 64;
/// `MP_SPEAKER_ID_NA`.
pub const MP_SPEAKER_ID_NA: u8 = 64;
/// `MP_SPEAKER_ID_COUNT`.
const MP_SPEAKER_ID_COUNT: u8 = 65;

/// `struct mp_chmap`.
#[derive(Clone, Copy)]
#[cfg_attr(not(aeneas), derive(Debug, PartialEq, Eq))]
pub struct MpChmap {
    /// `num`, the number of channels, at most [`MP_NUM_CHANNELS`]: the C
    /// reads past `speaker` with more.
    pub num: u8,
    /// `speaker`, the `MP_SPEAKER_ID_*` of each channel.
    pub speaker: [u8; MP_NUM_CHANNELS],
}

/// `mp_chmap_is_valid`.
#[must_use]
pub fn mp_chmap_is_valid(src: &MpChmap) -> bool {
    let mut mapped = [false; MP_SPEAKER_ID_COUNT as usize];
    let mut n = 0;
    while n < src.num as usize {
        let sp = src.speaker[n];
        if sp >= MP_SPEAKER_ID_COUNT || mapped[sp as usize] {
            return false;
        }
        if sp != MP_SPEAKER_ID_NA {
            mapped[sp as usize] = true;
        }
        n += 1;
    }
    src.num > 0
}

/// `mp_chmap_is_unknown`.
#[must_use]
pub fn mp_chmap_is_unknown(src: &MpChmap) -> bool {
    let mut n = 0;
    while n < src.num as usize {
        if src.speaker[n] != MP_SPEAKER_ID_NA {
            return false;
        }
        n += 1;
    }
    mp_chmap_is_valid(src)
}

/// The first loop of `mp_chmap_is_lavc`: whether the speakers increase.
fn speakers_increase(src: &MpChmap) -> bool {
    let mut n = 1;
    while n < src.num as usize {
        if src.speaker[n - 1] >= src.speaker[n] {
            return false;
        }
        n += 1;
    }
    true
}

/// The second loop: whether each speaker has a bit in a mask of `FFmpeg`.
fn speakers_have_bits(src: &MpChmap) -> bool {
    let mut n = 0;
    while n < src.num as usize {
        if src.speaker[n] >= 64 {
            return false;
        }
        n += 1;
    }
    true
}

/// `mp_chmap_is_lavc`.
///
/// # Panics
///
/// Never: a valid map that is not unknown has a speaker. The C asserts it.
#[must_use]
pub fn mp_chmap_is_lavc(src: &MpChmap) -> bool {
    if !mp_chmap_is_valid(src) {
        return false;
    }
    if mp_chmap_is_unknown(src) {
        return true;
    }
    assert!(src.num > 0);
    speakers_increase(src) && speakers_have_bits(src)
}

/// `mp_chmap_to_lavc_unchecked`.
#[must_use]
pub fn mp_chmap_to_lavc_unchecked(src: &MpChmap) -> u64 {
    if src.num > 64 {
        return 0;
    }
    if mp_chmap_is_unknown(src) {
        return if src.num == 64 {
            u64::MAX
        } else {
            (1_u64 << src.num) - 1
        };
    }
    let mut mask = 0;
    let mut n = 0;
    while n < src.num as usize {
        if src.speaker[n] < 64 {
            mask |= 1_u64 << src.speaker[n];
        }
        n += 1;
    }
    mask
}

/// `mp_chmap_to_lavc`.
#[must_use]
pub fn mp_chmap_to_lavc(src: &MpChmap) -> u64 {
    if !mp_chmap_is_lavc(src) {
        return 0;
    }
    mp_chmap_to_lavc_unchecked(src)
}

/// `mp_chmap_to_av_layout`: the layout the C writes to `*dst`.
#[must_use]
pub fn mp_chmap_to_av_layout(src: &MpChmap) -> AvChannelLayout {
    let mut dst = av_channel_layout_unspec(src.num as i32);
    if !mp_chmap_is_unknown(src) {
        let mask = mp_chmap_to_lavc(src);
        av_channel_layout_from_mask(&mut dst, mask);
    }
    dst
}
