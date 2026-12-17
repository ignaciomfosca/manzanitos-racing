"""Offline tests for the backend. Run: python3 tests/test_backend.py"""
import os
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "backend"))
import gt7  # noqa: E402
from salsa20 import salsa20_xor  # noqa: E402


def test_salsa20_official_vector():
    # eSTREAM Salsa20/20, 256-bit key, set 1, vector 0
    out = salsa20_xor(bytes([0x80]) + bytes(31), bytes(8), bytes(64)).hex().upper()
    assert out.startswith("E3BE8FDD8BECA2E3EA8EF9475B29A6E7"), out


def make_packet(ptype, speed_ms=50.0, rpm=6500.0, gear=3, throttle=255):
    size = gt7.PACKET_TYPES[ptype]["size"]
    p = bytearray(size)
    struct.pack_into("<I", p, 0, gt7.MAGIC)
    struct.pack_into("<f", p, 0x3C, rpm)
    struct.pack_into("<f", p, 0x4C, speed_ms)
    p[0x90] = (4 << 4) | gear
    p[0x91] = throttle
    iv1 = 0x12345678
    nonce = struct.pack("<II", iv1 ^ gt7.PACKET_TYPES[ptype]["xor"], iv1)
    enc = bytearray(salsa20_xor(gt7.KEY, nonce, bytes(p)))
    struct.pack_into("<I", enc, 0x40, iv1)  # GT7 leaves the IV readable
    return bytes(enc)


def test_decrypt_and_parse_every_type():
    for ptype in gt7.PACKET_TYPES:
        got, plain = gt7.decrypt(make_packet(ptype))
        assert got == ptype, (ptype, got)
        t = gt7.parse(plain)
        assert abs(t["speed_kmh"] - 180.0) < 0.01
        assert t["rpm"] == 6500.0
        assert t["gear"] == 3 and t["suggested_gear"] == 4
        assert round(t["throttle_pct"]) == 100


def test_garbage_is_rejected():
    assert gt7.decrypt(os.urandom(0x128)) == (None, None)


if __name__ == "__main__":
    for name, fn in list(globals().items()):
        if name.startswith("test_"):
            fn()
            print("ok", name)
