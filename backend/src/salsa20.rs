//! Salsa20 stream cipher.
//!
//! GT7 encrypts every telemetry packet with Salsa20. This file only needs to
//! turn the scrambled bytes back into readable ones; you never need to edit it.

/// One 64-byte block of key stream.
fn block(key: &[u32; 8], nonce: &[u32; 2], counter: u64) -> [u8; 64] {
    const C: [u32; 4] = [0x6170_7865, 0x3320_646E, 0x7962_2D32, 0x6B20_6574]; // "expand 32-byte k"
    let state: [u32; 16] = [
        C[0],
        key[0],
        key[1],
        key[2],
        key[3],
        C[1],
        nonce[0],
        nonce[1],
        counter as u32,
        (counter >> 32) as u32,
        C[2],
        key[4],
        key[5],
        key[6],
        key[7],
        C[3],
    ];
    let mut x = state;
    // One "quarter round" mixes four of the sixteen words.
    fn qr(x: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize) {
        x[b] ^= x[a].wrapping_add(x[d]).rotate_left(7);
        x[c] ^= x[b].wrapping_add(x[a]).rotate_left(9);
        x[d] ^= x[c].wrapping_add(x[b]).rotate_left(13);
        x[a] ^= x[d].wrapping_add(x[c]).rotate_left(18);
    }
    for _ in 0..10 {
        // 20 rounds = 10 double rounds: columns, then rows
        qr(&mut x, 0, 4, 8, 12);
        qr(&mut x, 5, 9, 13, 1);
        qr(&mut x, 10, 14, 2, 6);
        qr(&mut x, 15, 3, 7, 11);
        qr(&mut x, 0, 1, 2, 3);
        qr(&mut x, 5, 6, 7, 4);
        qr(&mut x, 10, 11, 8, 9);
        qr(&mut x, 15, 12, 13, 14);
    }
    let mut out = [0u8; 64];
    for i in 0..16 {
        out[i * 4..i * 4 + 4].copy_from_slice(&x[i].wrapping_add(state[i]).to_le_bytes());
    }
    out
}

/// Encrypts or decrypts (it is the same operation). key: 32 bytes, nonce: 8 bytes.
pub fn salsa20_xor(key: &[u8; 32], nonce: &[u8; 8], data: &[u8]) -> Vec<u8> {
    let mut k = [0u32; 8];
    for (i, w) in k.iter_mut().enumerate() {
        *w = u32::from_le_bytes(key[i * 4..i * 4 + 4].try_into().unwrap());
    }
    let n = [
        u32::from_le_bytes(nonce[0..4].try_into().unwrap()),
        u32::from_le_bytes(nonce[4..8].try_into().unwrap()),
    ];
    let mut out = data.to_vec();
    for (counter, chunk) in out.chunks_mut(64).enumerate() {
        let stream = block(&k, &n, counter as u64);
        for (b, s) in chunk.iter_mut().zip(stream) {
            *b ^= s;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn official_test_vector() {
        // eSTREAM Salsa20/20, 256-bit key, set 1, vector 0
        let mut key = [0u8; 32];
        key[0] = 0x80;
        let out = salsa20_xor(&key, &[0; 8], &[0; 64]);
        let hex: String = out[..16].iter().map(|b| format!("{b:02X}")).collect();
        assert_eq!(hex, "E3BE8FDD8BECA2E3EA8EF9475B29A6E7");
    }
}
