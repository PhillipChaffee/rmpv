//! AES as `stream_aes_ctr.c` uses it from libavutil (`libavutil/aes.h`):
//! a key schedule and the encryption of whole blocks.
//!
//! The C calls `av_aes_alloc`, `av_aes_init` and `av_aes_crypt`. AES is
//! fixed by FIPS 197, so the port computes it here in plain Rust, which
//! Aeneas translates, where a call into libavutil could only be opaque.
//! The differential tests compare it with libavutil's result.

/// The S-box of FIPS 197.
static SBOX: [u8; 256] = [
    0x63, 0x7c, 0x77, 0x7b, 0xf2, 0x6b, 0x6f, 0xc5, 0x30, 0x01, 0x67, 0x2b, 0xfe, 0xd7, 0xab, 0x76,
    0xca, 0x82, 0xc9, 0x7d, 0xfa, 0x59, 0x47, 0xf0, 0xad, 0xd4, 0xa2, 0xaf, 0x9c, 0xa4, 0x72, 0xc0,
    0xb7, 0xfd, 0x93, 0x26, 0x36, 0x3f, 0xf7, 0xcc, 0x34, 0xa5, 0xe5, 0xf1, 0x71, 0xd8, 0x31, 0x15,
    0x04, 0xc7, 0x23, 0xc3, 0x18, 0x96, 0x05, 0x9a, 0x07, 0x12, 0x80, 0xe2, 0xeb, 0x27, 0xb2, 0x75,
    0x09, 0x83, 0x2c, 0x1a, 0x1b, 0x6e, 0x5a, 0xa0, 0x52, 0x3b, 0xd6, 0xb3, 0x29, 0xe3, 0x2f, 0x84,
    0x53, 0xd1, 0x00, 0xed, 0x20, 0xfc, 0xb1, 0x5b, 0x6a, 0xcb, 0xbe, 0x39, 0x4a, 0x4c, 0x58, 0xcf,
    0xd0, 0xef, 0xaa, 0xfb, 0x43, 0x4d, 0x33, 0x85, 0x45, 0xf9, 0x02, 0x7f, 0x50, 0x3c, 0x9f, 0xa8,
    0x51, 0xa3, 0x40, 0x8f, 0x92, 0x9d, 0x38, 0xf5, 0xbc, 0xb6, 0xda, 0x21, 0x10, 0xff, 0xf3, 0xd2,
    0xcd, 0x0c, 0x13, 0xec, 0x5f, 0x97, 0x44, 0x17, 0xc4, 0xa7, 0x7e, 0x3d, 0x64, 0x5d, 0x19, 0x73,
    0x60, 0x81, 0x4f, 0xdc, 0x22, 0x2a, 0x90, 0x88, 0x46, 0xee, 0xb8, 0x14, 0xde, 0x5e, 0x0b, 0xdb,
    0xe0, 0x32, 0x3a, 0x0a, 0x49, 0x06, 0x24, 0x5c, 0xc2, 0xd3, 0xac, 0x62, 0x91, 0x95, 0xe4, 0x79,
    0xe7, 0xc8, 0x37, 0x6d, 0x8d, 0xd5, 0x4e, 0xa9, 0x6c, 0x56, 0xf4, 0xea, 0x65, 0x7a, 0xae, 0x08,
    0xba, 0x78, 0x25, 0x2e, 0x1c, 0xa6, 0xb4, 0xc6, 0xe8, 0xdd, 0x74, 0x1f, 0x4b, 0xbd, 0x8b, 0x8a,
    0x70, 0x3e, 0xb5, 0x66, 0x48, 0x03, 0xf6, 0x0e, 0x61, 0x35, 0x57, 0xb9, 0x86, 0xc1, 0x1d, 0x9e,
    0xe1, 0xf8, 0x98, 0x11, 0x69, 0xd9, 0x8e, 0x94, 0x9b, 0x1e, 0x87, 0xe9, 0xce, 0x55, 0x28, 0xdf,
    0x8c, 0xa1, 0x89, 0x0d, 0xbf, 0xe6, 0x42, 0x68, 0x41, 0x99, 0x2d, 0x0f, 0xb0, 0x54, 0xbb, 0x16,
];

/// `struct AVAES` after `av_aes_init` for encryption: the round keys, 16
/// bytes each, and how many rounds follow the first key.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct AvAes {
    /// `round_key`: `16 * (rounds + 1)` bytes.
    pub round_key: Vec<u8>,
    /// `rounds`: 10, 12 or 14.
    pub rounds: i32,
}

/// Multiplication by `x` in the field of AES.
fn xtime(b: u8) -> u8 {
    let doubled = (b & 0x7f) << 1;
    if b & 0x80 != 0 {
        doubled ^ 0x1b
    } else {
        doubled
    }
}

/// `av_aes_alloc` and `av_aes_init(a, key, key_bits, 0)`: `None` where the
/// C returns a negative error, for a `key_bits` that is not 128, 192 or
/// 256. `key` holds `key_bits / 8` bytes.
#[must_use]
pub fn av_aes_init(key: &[u8], key_bits: i32) -> Option<AvAes> {
    if key_bits != 128 && key_bits != 192 && key_bits != 256 {
        return None;
    }
    let nk = (key_bits / 32) as usize;
    let rounds = (nk + 6) as i32;
    let total = 16 * (rounds as usize + 1);
    let mut w = vec![0_u8; total];
    let mut i = 0;
    while i < 4 * nk {
        w[i] = key[i];
        i += 1;
    }
    let mut rcon: u8 = 1;
    let mut word = nk;
    while 4 * word < total {
        let at = 4 * word;
        let mut t = [w[at - 4], w[at - 3], w[at - 2], w[at - 1]];
        if word % nk == 0 {
            t = [
                SBOX[t[1] as usize] ^ rcon,
                SBOX[t[2] as usize],
                SBOX[t[3] as usize],
                SBOX[t[0] as usize],
            ];
            rcon = xtime(rcon);
        } else if nk > 6 && word % nk == 4 {
            t = [
                SBOX[t[0] as usize],
                SBOX[t[1] as usize],
                SBOX[t[2] as usize],
                SBOX[t[3] as usize],
            ];
        }
        let mut k = 0;
        while k < 4 {
            w[at + k] = w[at - 4 * nk + k] ^ t[k];
            k += 1;
        }
        word += 1;
    }
    Some(AvAes {
        round_key: w,
        rounds,
    })
}

/// `AddRoundKey` with round key `round`.
fn add_round_key(a: &AvAes, state: &mut [u8; 16], round: usize) {
    let mut i = 0;
    while i < 16 {
        state[i] ^= a.round_key[16 * round + i];
        i += 1;
    }
}

/// `SubBytes` and `ShiftRows`. Byte `4 * c + r` of a block is row `r` of
/// column `c`; row `r` moves `r` columns to the left.
fn sub_shift(state: &[u8; 16]) -> [u8; 16] {
    let mut out = [0_u8; 16];
    let mut i = 0;
    while i < 16 {
        let r = i % 4;
        let c = i / 4;
        out[i] = SBOX[state[4 * ((c + r) % 4) + r] as usize];
        i += 1;
    }
    out
}

/// `MixColumns`.
fn mix_columns(state: &[u8; 16]) -> [u8; 16] {
    let mut out = [0_u8; 16];
    let mut c = 0;
    while c < 4 {
        let a0 = state[4 * c];
        let a1 = state[4 * c + 1];
        let a2 = state[4 * c + 2];
        let a3 = state[4 * c + 3];
        let all = a0 ^ a1 ^ a2 ^ a3;
        out[4 * c] = a0 ^ all ^ xtime(a0 ^ a1);
        out[4 * c + 1] = a1 ^ all ^ xtime(a1 ^ a2);
        out[4 * c + 2] = a2 ^ all ^ xtime(a2 ^ a3);
        out[4 * c + 3] = a3 ^ all ^ xtime(a3 ^ a0);
        c += 1;
    }
    out
}

/// The encryption of one block.
fn encrypt_block(a: &AvAes, block: &[u8; 16]) -> [u8; 16] {
    let mut state = *block;
    add_round_key(a, &mut state, 0);
    let mut round = 1;
    while round < a.rounds as usize {
        state = mix_columns(&sub_shift(&state));
        add_round_key(a, &mut state, round);
        round += 1;
    }
    state = sub_shift(&state);
    add_round_key(a, &mut state, a.rounds as usize);
    state
}

/// `av_aes_crypt(a, buf, buf, count, NULL, 0)`: encrypts the first `count`
/// blocks of 16 bytes of `buf` in place, each on its own (ECB).
pub fn av_aes_crypt(a: &AvAes, buf: &mut [u8], count: i32) {
    let mut n = 0;
    while n < count as usize {
        let mut block = [0_u8; 16];
        let mut i = 0;
        while i < 16 {
            block[i] = buf[16 * n + i];
            i += 1;
        }
        let out = encrypt_block(a, &block);
        i = 0;
        while i < 16 {
            buf[16 * n + i] = out[i];
            i += 1;
        }
        n += 1;
    }
}

#[cfg(test)]
#[expect(
    clippy::unwrap_used,
    reason = "a test that meets a surprise should fail there"
)]
mod tests {
    use super::{av_aes_crypt, av_aes_init};

    /// The example vectors of FIPS 197, appendix C.
    #[test]
    fn fips_197_vectors() {
        let plain: Vec<u8> = (0..16).map(|i| i * 0x11).collect();
        let wants: [(usize, [u8; 16]); 3] = [
            (
                16,
                [
                    0x69, 0xc4, 0xe0, 0xd8, 0x6a, 0x7b, 0x04, 0x30, 0xd8, 0xcd, 0xb7, 0x80, 0x70,
                    0xb4, 0xc5, 0x5a,
                ],
            ),
            (
                24,
                [
                    0xdd, 0xa9, 0x7c, 0xa4, 0x86, 0x4c, 0xdf, 0xe0, 0x6e, 0xaf, 0x70, 0xa0, 0xec,
                    0x0d, 0x71, 0x91,
                ],
            ),
            (
                32,
                [
                    0x8e, 0xa2, 0xb7, 0xca, 0x51, 0x67, 0x45, 0xbf, 0xea, 0xfc, 0x49, 0x90, 0x4b,
                    0x49, 0x60, 0x89,
                ],
            ),
        ];
        for (len, want) in wants {
            let key: Vec<u8> = (0..len as u8).collect();
            let aes = av_aes_init(&key, len as i32 * 8).unwrap();
            let mut buf = plain.clone();
            av_aes_crypt(&aes, &mut buf, 1);
            assert_eq!(buf, want);
        }
        assert!(av_aes_init(&[0; 16], 127).is_none());
    }
}
