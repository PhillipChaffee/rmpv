//! What the port carries of `audio/chmap.c` and `audio/chmap_avchannel.c`.

use rmpv_common::chmap::{self as port, MpChmap};
use rmpv_common_difftest::av::from_c_layout;
use rmpv_common_difftest::{N, run};
use rmpv_misc_difftest::c;
use rmpv_misc_difftest::ffi;
use rmpv_misc_difftest::input::Rng;

/// A channel map: with speakers in order, unknown ones, one speaker twice,
/// ids without a bit in a mask, or any bytes.
pub(crate) fn chmap(rng: &mut Rng) -> MpChmap {
    let num = rng.pick(&[0, 1, 2, 2, 6, 8, 63, 64]);
    let kind = rng.below(6);
    let mut map = MpChmap {
        num,
        speaker: [0; 64],
    };
    let mut next = 0_u8;
    for speaker in &mut map.speaker {
        *speaker = match kind {
            0 => 64,
            1 => rng.next_u64() as u8,
            2 => rng.below(70) as u8,
            _ => next,
        };
        next = next.wrapping_add(1 + if num < 9 { rng.below(4) as u8 } else { 0 });
    }
    if rng.chance(5) {
        let n = rng.below(8);
        map.speaker[n] = rng.pick(&[0, 1, 63, 64, 65]);
    }
    map
}

#[test]
fn mp_chmap() {
    run(
        "mp_chmap_is_valid, mp_chmap_is_unknown, mp_chmap_is_lavc, mp_chmap_to_lavc_unchecked, \
         mp_chmap_to_lavc, mp_chmap_to_av_layout",
        300,
        5 * N,
        |rng| {
            let map = chmap(rng);
            let c_map = ffi::MpChmap {
                num: map.num,
                speaker: map.speaker,
            };
            let m = &raw const c_map;
            assert_eq!(c!(mp_chmap_is_valid(m)), port::mp_chmap_is_valid(&map));
            assert_eq!(c!(mp_chmap_is_unknown(m)), port::mp_chmap_is_unknown(&map));
            assert_eq!(c!(mp_chmap_is_lavc(m)), port::mp_chmap_is_lavc(&map));
            assert_eq!(
                c!(mp_chmap_to_lavc_unchecked(m)),
                port::mp_chmap_to_lavc_unchecked(&map)
            );
            assert_eq!(c!(mp_chmap_to_lavc(m)), port::mp_chmap_to_lavc(&map));
            let want = ffi::filled(|dst| c!(mp_chmap_to_av_layout(dst, m)));
            assert_eq!(
                from_c_layout(&want),
                port::mp_chmap_to_av_layout(&map),
                "{map:?}"
            );
        },
    );
}
