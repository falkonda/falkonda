//! The parts of the first ESP32 that calculate for ciphers. They get their numbers only from registers, and are done at
//! once here.

use super::front::OWN;
use super::{Parts, source};
use aes::cipher::{BlockDecrypt, BlockEncrypt, KeyInit, generic_array::GenericArray};
use num_bigint::BigUint;

pub(super) const CIPHER: u32 = 0x6000_1000;
pub(super) const LONG: u32 = 0x6000_2000;
pub(super) const DIGEST: u32 = 0x6000_3000;

/// The checksums so far, one for each kind of them. The two long kinds share one.
#[derive(Clone, Copy, Debug, Default)]
pub struct Digests {
    oldest: [u32; 5],
    usual: [u32; 8],
    long: [u64; 8],
}

const OLDEST: [u32; 5] = [0x6745_2301, 0xEFCD_AB89, 0x98BA_DCFE, 0x1032_5476, 0xC3D2_E1F0];
const USUAL: [u32; 8] = [
    0x6A09_E667, 0xBB67_AE85, 0x3C6E_F372, 0xA54F_F53A, 0x510E_527F, 0x9B05_688C, 0x1F83_D9AB, 0x5BE0_CD19,
];
const LONGER: [u64; 8] = [
    0xCBBB_9D5D_C105_9ED8, 0x629A_292A_367C_D507, 0x9159_015A_3070_DD17, 0x152F_ECD8_F70E_5939,
    0x6733_2667_FFC0_0B31, 0x8EB4_4A87_6858_1511, 0xDB0C_2E0D_64F9_8FA7, 0x47B5_481D_BEFA_4FA4,
];
const LONGEST: [u64; 8] = [
    0x6A09_E667_F3BC_C908, 0xBB67_AE85_84CA_A73B, 0x3C6E_F372_FE94_F82B, 0xA54F_F53A_5F1D_36F1,
    0x510E_527F_ADE6_82D1, 0x9B05_688C_2B3E_6C1F, 0x1F83_D9AB_FB41_BD6B, 0x5BE0_CD19_137E_2179,
];

impl Parts {
    fn own_words(&self, at: u32, count: u32) -> Vec<u32> {
        (0..count).map(|k| self.own(at + k * 4)).collect()
    }

    pub(super) fn write_first_digest(&mut self, k: u32, value: u32) {
        self.set_own(DIGEST + k, value);
        if k < 0x80 || value & 1 == 0 {
            return;
        }
        // Four registers for each kind: begin, go on, show, and whether it is busy.
        let (kind, does) = ((k - 0x80) / 16, k / 4 % 4);
        self.set_own(DIGEST + k, 0);
        let text = self.own_words(DIGEST, if kind < 2 { 16 } else { 32 });
        let text: Vec<u8> = text.into_iter().flat_map(u32::to_be_bytes).collect();
        let d = &mut self.digests;
        match (kind, does) {
            (0, 0) => d.oldest = OLDEST,
            (1, 0) => d.usual = USUAL,
            (2, 0) => d.long = LONGER,
            (_, 0) => d.long = LONGEST,
            _ => {}
        }
        match (kind, does) {
            (0, 0 | 1) => sha1::compress(&mut d.oldest, &[*GenericArray::from_slice(&text)]),
            (1, 0 | 1) => sha2::compress256(&mut d.usual, &[*GenericArray::from_slice(&text)]),
            (_, 0 | 1) => sha2::compress512(&mut d.long, &[*GenericArray::from_slice(&text)]),
            (_, 2) => {
                let words: Vec<u32> = match kind {
                    0 => d.oldest.to_vec(),
                    1 => d.usual.to_vec(),
                    _ => d.long.iter().flat_map(|w| [(w >> 32) as u32, *w as u32]).collect(),
                };
                (0..).zip(words).for_each(|(k, w)| self.set_own(DIGEST + k * 4, w));
            }
            _ => {}
        }
    }

    pub(super) fn write_first_cipher(&mut self, k: u32, value: u32) {
        if k != 0 {
            self.set_own(CIPHER + k, value);
        } else if value & 1 != 0 {
            let mode = self.own(CIPHER + 8);
            let bytes = |words: Vec<u32>| words.into_iter().flat_map(u32::to_le_bytes).collect::<Vec<u8>>();
            let key = bytes(self.own_words(CIPHER + 0x10, 4 + (mode & 3).min(2) * 2));
            let mut block = *GenericArray::from_slice(&bytes(self.own_words(CIPHER + 0x30, 4)));
            let key = &key[..];
            match (mode & 3, mode >> 2 & 1) {
                (0, 0) => aes::Aes128::new(key.into()).encrypt_block(&mut block),
                (0, _) => aes::Aes128::new(key.into()).decrypt_block(&mut block),
                (1, 0) => aes::Aes192::new(key.into()).encrypt_block(&mut block),
                (1, _) => aes::Aes192::new(key.into()).decrypt_block(&mut block),
                (_, 0) => aes::Aes256::new(key.into()).encrypt_block(&mut block),
                (_, _) => aes::Aes256::new(key.into()).decrypt_block(&mut block),
            }
            self.set_bytes(CIPHER + OWN + 0x30, &block);
        }
    }

    pub(super) fn write_first_long(&mut self, k: u32, value: u32) {
        const Z: u32 = LONG + 0x200;
        const Y: u32 = LONG + 0x400;
        const X: u32 = LONG + 0x600;
        self.set_own(LONG + k, value);
        if value & 1 == 0 || !matches!(k, 0x808 | 0x810 | 0x814) {
            return;
        }
        if k == 0x814 {
            self.set_own(LONG + k, 0);
            return self.raise(source::LONG, false);
        }
        let mode = self.own(LONG + if k == 0x808 { 0x804 } else { 0x80C });
        let words = ((mode & 7) + 1) * 16;
        let number = |at: u32, words: u32| BigUint::new(self.own_words(at, words));
        let m = number(LONG, words);
        let z = if k == 0x810 && mode >> 3 & 1 != 0 {
            // One of the two is in the upper half of the place for the result.
            number(X, words / 2) * number(Z + words * 2, words / 2)
        } else if m == BigUint::ZERO {
            m
        } else if k == 0x808 {
            number(X, words).modpow(&number(Y, words), &m)
        } else {
            // By the way of Montgomery: the product, divided by a power of two that is as long as the numbers.
            let power = BigUint::from(1u8) << (words * 32);
            let back = (power % &m).modinv(&m).unwrap_or_default();
            number(X, words) * number(Z, words) * back % &m
        };
        let mut digits = z.to_u32_digits();
        digits.resize(words as usize, 0);
        (0..).zip(digits).for_each(|(k, w)| self.set_own(Z + k * 4, w));
        self.set_own(LONG + 0x814, 1);
        self.raise(source::LONG, true);
    }
}
