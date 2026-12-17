"""Salsa20 stream cipher in plain Python (no installs needed).

GT7 encrypts every telemetry packet with Salsa20. This file only needs to
turn the scrambled bytes back into readable ones; you never need to edit it.
"""
import struct

_MASK = 0xFFFFFFFF


def _rotl(v, c):
    return ((v << c) & _MASK) | (v >> (32 - c))


def _block(key_words, nonce_words, counter):
    c = (0x61707865, 0x3320646E, 0x79622D32, 0x6B206574)  # "expand 32-byte k"
    k = key_words
    state = [
        c[0], k[0], k[1], k[2],
        k[3], c[1], nonce_words[0], nonce_words[1],
        counter & _MASK, (counter >> 32) & _MASK, c[2], k[4],
        k[5], k[6], k[7], c[3],
    ]
    x = list(state)
    for _ in range(10):  # 20 rounds = 10 double rounds
        # columns
        x[4] ^= _rotl((x[0] + x[12]) & _MASK, 7)
        x[8] ^= _rotl((x[4] + x[0]) & _MASK, 9)
        x[12] ^= _rotl((x[8] + x[4]) & _MASK, 13)
        x[0] ^= _rotl((x[12] + x[8]) & _MASK, 18)
        x[9] ^= _rotl((x[5] + x[1]) & _MASK, 7)
        x[13] ^= _rotl((x[9] + x[5]) & _MASK, 9)
        x[1] ^= _rotl((x[13] + x[9]) & _MASK, 13)
        x[5] ^= _rotl((x[1] + x[13]) & _MASK, 18)
        x[14] ^= _rotl((x[10] + x[6]) & _MASK, 7)
        x[2] ^= _rotl((x[14] + x[10]) & _MASK, 9)
        x[6] ^= _rotl((x[2] + x[14]) & _MASK, 13)
        x[10] ^= _rotl((x[6] + x[2]) & _MASK, 18)
        x[3] ^= _rotl((x[15] + x[11]) & _MASK, 7)
        x[7] ^= _rotl((x[3] + x[15]) & _MASK, 9)
        x[11] ^= _rotl((x[7] + x[3]) & _MASK, 13)
        x[15] ^= _rotl((x[11] + x[7]) & _MASK, 18)
        # rows
        x[1] ^= _rotl((x[0] + x[3]) & _MASK, 7)
        x[2] ^= _rotl((x[1] + x[0]) & _MASK, 9)
        x[3] ^= _rotl((x[2] + x[1]) & _MASK, 13)
        x[0] ^= _rotl((x[3] + x[2]) & _MASK, 18)
        x[6] ^= _rotl((x[5] + x[4]) & _MASK, 7)
        x[7] ^= _rotl((x[6] + x[5]) & _MASK, 9)
        x[4] ^= _rotl((x[7] + x[6]) & _MASK, 13)
        x[5] ^= _rotl((x[4] + x[7]) & _MASK, 18)
        x[11] ^= _rotl((x[10] + x[9]) & _MASK, 7)
        x[8] ^= _rotl((x[11] + x[10]) & _MASK, 9)
        x[9] ^= _rotl((x[8] + x[11]) & _MASK, 13)
        x[10] ^= _rotl((x[9] + x[8]) & _MASK, 18)
        x[12] ^= _rotl((x[15] + x[14]) & _MASK, 7)
        x[13] ^= _rotl((x[12] + x[15]) & _MASK, 9)
        x[14] ^= _rotl((x[13] + x[12]) & _MASK, 13)
        x[15] ^= _rotl((x[14] + x[13]) & _MASK, 18)
    return struct.pack("<16I", *(((a + b) & _MASK) for a, b in zip(x, state)))


def salsa20_xor(key, nonce, data):
    """Encrypt or decrypt (it is the same operation). key: 32 bytes, nonce: 8 bytes."""
    key_words = struct.unpack("<8I", key)
    nonce_words = struct.unpack("<2I", nonce)
    out = bytearray(len(data))
    for counter, start in enumerate(range(0, len(data), 64)):
        stream = _block(key_words, nonce_words, counter)
        chunk = data[start:start + 64]
        for i, b in enumerate(chunk):
            out[start + i] = b ^ stream[i]
    return bytes(out)
