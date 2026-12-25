//! SHA-256 (FIPS 180-4): what names a history blob and an entry (docs/daemon.md, "Storage";
//! docs/sharing.md, "Shape"). The link's cryptography does not use it.
//!
//! What is hashed is clipboard contents, passwords included: no branch and no index depends on the
//! data, only on its length. Keep it so.
#![deny(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::string_slice,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented
)]

use std::fmt;

/// The first 32 bits of the fractional parts of the square roots of the first 8 primes (§5.3.3).
const INITIAL: [u32; 8] = [
    0x6a09_e667,
    0xbb67_ae85,
    0x3c6e_f372,
    0xa54f_f53a,
    0x510e_527f,
    0x9b05_688c,
    0x1f83_d9ab,
    0x5be0_cd19,
];
/// The same of the cube roots of the first 64 primes (§4.2.2).
const K: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

const BLOCK: usize = 64;
/// Bytes the message's length in bits takes at the end of the last block.
const LENGTH: usize = 8;

/// A hash being computed. [`Sha256::digest`] hashes bytes already together.
#[derive(Clone)]
pub struct Sha256 {
    state: [u32; 8],
    /// The bytes since the last whole block: the first `held` of these.
    pending: [u8; BLOCK],
    held: usize,
    /// Bytes given so far.
    len: u64,
}

impl Default for Sha256 {
    fn default() -> Self {
        Self::new()
    }
}

/// Never the pending bytes, which are contents, nor the state, which names them.
impl fmt::Debug for Sha256 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Sha256({} bytes so far)", self.len)
    }
}

impl Sha256 {
    #[must_use]
    pub fn new() -> Self {
        Sha256 { state: INITIAL, pending: [0; BLOCK], held: 0, len: 0 }
    }

    #[must_use]
    pub fn digest(bytes: &[u8]) -> [u8; 32] {
        let mut hash = Self::new();
        hash.update(bytes);
        hash.finish()
    }

    /// Hashes `bytes` after those already given; how they are split between calls does not matter.
    pub fn update(&mut self, bytes: &[u8]) {
        // The standard hashes less than 2^61 bytes; no input here comes near it.
        self.len = self.len.wrapping_add(u64::try_from(bytes.len()).unwrap_or(u64::MAX));
        let (fill, rest) = bytes.split_at(bytes.len().min(BLOCK.saturating_sub(self.held)));
        self.hold(fill);
        if self.held < BLOCK {
            return;
        }
        compress(&mut self.state, &[self.pending]);
        self.held = 0;
        let (blocks, tail) = rest.as_chunks::<BLOCK>();
        compress(&mut self.state, blocks);
        self.hold(tail);
    }

    /// The hash of every byte given (§5.1.1: a 1 bit, zeros, and the length in bits, filling a
    /// block).
    #[must_use]
    pub fn finish(mut self) -> [u8; 32] {
        let bits = self.len.wrapping_mul(8);
        self.update(&[0x80]);
        let zeros = BLOCK
            .saturating_mul(2)
            .saturating_sub(LENGTH)
            .saturating_sub(self.held)
            .checked_rem(BLOCK)
            .unwrap_or(0);
        self.update([0; BLOCK].get(..zeros).unwrap_or_default());
        self.update(&bits.to_be_bytes());
        let mut out = [0; 32];
        for (bytes, word) in out.as_chunks_mut::<4>().0.iter_mut().zip(self.state) {
            *bytes = word.to_be_bytes();
        }
        out
    }

    /// Appends `bytes`, which fit, to the pending ones.
    fn hold(&mut self, bytes: &[u8]) {
        for (slot, byte) in self.pending.iter_mut().skip(self.held).zip(bytes) {
            *slot = *byte;
        }
        self.held = self.held.saturating_add(bytes.len());
    }
}

/// §6.2.2, on each block in turn. The message schedule is kept as its last 16 words, computed 16
/// at a time; the working variables stay in place and their names turn instead.
#[allow(clippy::many_single_char_names, reason = "the standard's names")]
fn compress(state: &mut [u32; 8], blocks: &[[u8; BLOCK]]) {
    for block in blocks {
        let mut w = [0; 16];
        for (word, bytes) in w.iter_mut().zip(block.as_chunks::<4>().0) {
            *word = u32::from_be_bytes(*bytes);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
        for (sixteen, k) in K.as_chunks::<16>().0.iter().enumerate() {
            if sixteen > 0 {
                w = schedule(w);
            }
            let mut kw = [0u32; 16];
            for ((sum, k), w) in kw.iter_mut().zip(k).zip(w) {
                *sum = k.wrapping_add(w);
            }
            for &[p, q, r, s, t, u, v, x] in kw.as_chunks::<8>().0 {
                (d, h) = round([a, b, c, d, e, f, g, h], p);
                (c, g) = round([h, a, b, c, d, e, f, g], q);
                (b, f) = round([g, h, a, b, c, d, e, f], r);
                (a, e) = round([f, g, h, a, b, c, d, e], s);
                (h, d) = round([e, f, g, h, a, b, c, d], t);
                (g, c) = round([d, e, f, g, h, a, b, c], u);
                (f, b) = round([c, d, e, f, g, h, a, b], v);
                (e, a) = round([b, c, d, e, f, g, h, a], x);
            }
        }
        for (word, add) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *word = word.wrapping_add(add);
        }
    }
}

/// One round, given K + W: the new `e` and `a`, which take the places of `d` and `h`.
#[allow(clippy::many_single_char_names, reason = "the standard's names")]
#[inline]
fn round([a, b, c, d, e, f, g, h]: [u32; 8], kw: u32) -> (u32, u32) {
    // Ch as g ^ (e & (f ^ g)), and Maj as b ^ ((a ^ b) & (b ^ c)): the same functions (§4.1.2).
    let t1 = h
        .wrapping_add(e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25))
        .wrapping_add(g ^ (e & (f ^ g)))
        .wrapping_add(kw);
    let t2 = (a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22))
        .wrapping_add(b ^ ((a ^ b) & (b ^ c)));
    (d.wrapping_add(t1), t1.wrapping_add(t2))
}

/// The 16 words of the message schedule after `w`.
fn schedule(w: [u32; 16]) -> [u32; 16] {
    let next = |back16: u32, back15: u32, back7: u32, back2: u32| {
        let s0 = back15.rotate_right(7) ^ back15.rotate_right(18) ^ (back15 >> 3);
        let s1 = back2.rotate_right(17) ^ back2.rotate_right(19) ^ (back2 >> 10);
        back16.wrapping_add(s0).wrapping_add(back7).wrapping_add(s1)
    };
    let [w0, w1, w2, w3, w4, w5, w6, w7, w8, w9, w10, w11, w12, w13, w14, w15] = w;
    let n0 = next(w0, w1, w9, w14);
    let n1 = next(w1, w2, w10, w15);
    let n2 = next(w2, w3, w11, n0);
    let n3 = next(w3, w4, w12, n1);
    let n4 = next(w4, w5, w13, n2);
    let n5 = next(w5, w6, w14, n3);
    let n6 = next(w6, w7, w15, n4);
    let n7 = next(w7, w8, n0, n5);
    let n8 = next(w8, w9, n1, n6);
    let n9 = next(w9, w10, n2, n7);
    let n10 = next(w10, w11, n3, n8);
    let n11 = next(w11, w12, n4, n9);
    let n12 = next(w12, w13, n5, n10);
    let n13 = next(w13, w14, n6, n11);
    let n14 = next(w14, w15, n7, n12);
    let n15 = next(w15, n0, n8, n13);
    [n0, n1, n2, n3, n4, n5, n6, n7, n8, n9, n10, n11, n12, n13, n14, n15]
}
