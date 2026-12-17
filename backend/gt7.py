"""Everything about GT7's telemetry packets: how to ask for them,
how to decrypt them, and where each value sits inside the bytes.

Field positions come from the community's reverse engineering of the
"Simulator Interface" that GT7 sends on the local network.
"""
import struct
from salsa20 import salsa20_xor

SEND_PORT = 33739     # we send the heartbeat to this port on the PS5
RECEIVE_PORT = 33740  # the PS5 sends telemetry back to this port on our computer

KEY = b"Simulator Interface Packet GT7 ver 0.0"[:32]
MAGIC = 0x47375330  # the first 4 bytes of every packet once decrypted ("G7S0")

# Each packet type asks for a different amount of data and uses its own
# number to build the decryption nonce. "A" is the original, "B" and "~"
# add more fields at the end (newer GT7 versions).
PACKET_TYPES = {
    "A": {"xor": 0xDEADBEAF, "size": 0x128},
    "B": {"xor": 0xDEADBEEF, "size": 0x13C},
    "~": {"xor": 0x55FABB4F, "size": 0x158},
}


def decrypt(data):
    """Returns (packet_type, plain_bytes) or (None, None) if it does not decrypt."""
    if len(data) < 0x44:
        return None, None
    iv1 = struct.unpack_from("<I", data, 0x40)[0]
    # Try the type that matches the size first, then the others.
    order = sorted(PACKET_TYPES, key=lambda t: PACKET_TYPES[t]["size"] != len(data))
    for ptype in order:
        iv2 = iv1 ^ PACKET_TYPES[ptype]["xor"]
        nonce = struct.pack("<II", iv2, iv1)
        plain = salsa20_xor(KEY, nonce, data)
        if struct.unpack_from("<I", plain, 0)[0] == MAGIC:
            return ptype, plain
    return None, None


def _f(p, off):
    return struct.unpack_from("<f", p, off)[0]


def _i(p, off):
    return struct.unpack_from("<i", p, off)[0]


def _h(p, off):
    return struct.unpack_from("<h", p, off)[0]


def parse(p):
    """Turns decrypted bytes into a dictionary of readable values."""
    gear_byte = p[0x90]
    flags = struct.unpack_from("<H", p, 0x8E)[0]
    return {
        "packet_id": _i(p, 0x70),
        "speed_kmh": _f(p, 0x4C) * 3.6,  # the game sends meters per second
        "rpm": _f(p, 0x3C),
        "rpm_alert_min": _h(p, 0x88),
        "rpm_alert_max": _h(p, 0x8A),
        "gear": gear_byte & 0x0F,             # 0 = reverse, 15 = neutral
        "suggested_gear": gear_byte >> 4,     # 15 = no suggestion
        "throttle_pct": p[0x91] / 2.55,
        "brake_pct": p[0x92] / 2.55,
        "fuel_level": _f(p, 0x44),
        "fuel_capacity": _f(p, 0x48),
        "boost_bar": _f(p, 0x50) - 1,
        "oil_pressure": _f(p, 0x54),
        "water_temp_c": _f(p, 0x58),
        "oil_temp_c": _f(p, 0x5C),
        "tire_temp_c": [_f(p, 0x60 + 4 * i) for i in range(4)],  # FL FR RL RR
        "lap": _h(p, 0x74),
        "total_laps": _h(p, 0x76),
        "best_lap_ms": _i(p, 0x78),
        "last_lap_ms": _i(p, 0x7C),
        "race_position": _h(p, 0x84),
        "total_cars": _h(p, 0x86),
        "car_id": _i(p, 0x124),
        "position_xyz": [_f(p, 0x04 + 4 * i) for i in range(3)],
        "on_track": bool(flags & 0x0001),
        "paused": bool(flags & 0x0002),
        "loading": bool(flags & 0x0004),
        "in_gear": bool(flags & 0x0008),
        "rev_limiter": bool(flags & 0x0020),
        "handbrake": bool(flags & 0x0040),
        "lights": bool(flags & 0x0080),
        "asm_active": bool(flags & 0x0400),
        "tcs_active": bool(flags & 0x0800),
    }


def gear_label(g):
    return {0: "R", 15: "N"}.get(g, str(g))


def format_lap(ms):
    if ms is None or ms < 0:
        return "--:--.---"
    return f"{ms // 60000}:{(ms // 1000) % 60:02d}.{ms % 1000:03d}"
