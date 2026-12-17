"""Everything about GT7's telemetry packets: how to ask for them,
how to decrypt them, and where each value sits inside the bytes.

Field positions come from the community's reverse engineering of the
"Simulator Interface" that GT7 sends on the local network.
"""
import math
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


def _v(p, off, n):
    return list(struct.unpack_from(f"<{n}f", p, off))


G = 9.80665  # m/s2 in one G


def parse(p):
    """Turns decrypted bytes into a dictionary of readable values.

    Wheel and tyre lists are always in the order FL, FR, RL, RR.
    Values marked (B) or (~) are None when the PS5 sent a smaller packet type.
    """
    gear_byte = p[0x90]
    flags = struct.unpack_from("<H", p, 0x8E)[0]
    t = {
        # Driving
        "speed_kmh": _f(p, 0x4C) * 3.6,  # the game sends meters per second
        "rpm": _f(p, 0x3C),
        "rpm_alert_min": _h(p, 0x88),     # shift lights start here
        "rpm_alert_max": _h(p, 0x8A),     # shift lights full here
        "gear": gear_byte & 0x0F,             # 0 = reverse, 15 = neutral
        "suggested_gear": gear_byte >> 4,     # 15 = no suggestion
        "throttle_pct": p[0x91] / 2.55,
        "brake_pct": p[0x92] / 2.55,
        "clutch_pedal": _f(p, 0xF4),          # 0 to 1
        "clutch_engagement": _f(p, 0xF8),     # 0 to 1
        "rpm_after_clutch": _f(p, 0xFC),
        # Laps and timing
        "lap": _h(p, 0x74),
        "total_laps": _h(p, 0x76),            # 0 in time trial
        "best_lap_ms": _i(p, 0x78),           # -1 until a lap is done
        "last_lap_ms": _i(p, 0x7C),
        "time_of_day_ms": _i(p, 0x80),        # in-game clock
        "start_position": _h(p, 0x84),        # only before the start, -1 after
        "cars_in_race": _h(p, 0x86),          # only before the start
        # Fuel and engine
        "fuel_level": _f(p, 0x44),
        "fuel_capacity": _f(p, 0x48),
        "boost_bar": _f(p, 0x50) - 1,         # sent with +1
        "oil_pressure_bar": _f(p, 0x54),
        "water_temp_c": _f(p, 0x58),          # always 85
        "oil_temp_c": _f(p, 0x5C),            # always 110
        # Tyres and suspension
        "tyre_temp_c": _v(p, 0x60, 4),
        "wheel_rps": _v(p, 0xA4, 4),          # radians per second, negative = forward
        "tyre_radius_m": _v(p, 0xB4, 4),
        "suspension_m": _v(p, 0xC4, 4),
        "ride_height_m": _f(p, 0x38),
        # Motion and position
        "position_xyz": _v(p, 0x04, 3),       # meters
        "velocity_xyz": _v(p, 0x10, 3),       # m/s
        "rotation_pyr": _v(p, 0x1C, 3),       # pitch, yaw, roll, -1 to 1
        "heading_north": _f(p, 0x28),         # 1 = north, 0 = south
        "angular_velocity_xyz": _v(p, 0x2C, 3),  # rad/s
        "road_plane_xyz": _v(p, 0x94, 3),
        "road_plane_distance": _f(p, 0xA0),
        # Car
        "car_id": _i(p, 0x124),
        "gear_ratios": [r for r in _v(p, 0x104, 8) if r > 0],
        "top_speed_gearing_kmh": _h(p, 0x8C),
        "transmission_top_speed": _f(p, 0x100),
        # Status flags
        "on_track": bool(flags & 0x0001),
        "paused": bool(flags & 0x0002),
        "loading": bool(flags & 0x0004),
        "in_gear": bool(flags & 0x0008),
        "has_turbo": bool(flags & 0x0010),
        "rev_limiter": bool(flags & 0x0020),
        "handbrake": bool(flags & 0x0040),
        "lights": bool(flags & 0x0080),
        "high_beam": bool(flags & 0x0100),
        "low_beam": bool(flags & 0x0200),
        "asm_active": bool(flags & 0x0400),
        "tcs_active": bool(flags & 0x0800),
        # Packet info
        "packet_id": _i(p, 0x70),
        # Type B extras
        "steering_deg": None, "steering_speed": None,
        "g_lateral": None, "g_vertical": None, "g_longitudinal": None,
        # Type ~ extras
        "throttle_filtered_pct": None, "brake_filtered_pct": None,
        "wheel_torque": None, "energy_recovery": None,
    }
    if len(p) >= 0x13C:
        t["steering_deg"] = math.degrees(_f(p, 0x128))
        t["steering_speed"] = math.degrees(_f(p, 0x12C))  # deg/s (community guess)
        t["g_lateral"] = _f(p, 0x130) / G       # sway
        t["g_vertical"] = _f(p, 0x134) / G      # heave
        t["g_longitudinal"] = _f(p, 0x138) / G  # surge: + accelerating, - braking
    if len(p) >= 0x158:
        t["throttle_filtered_pct"] = p[0x13C] / 2.55  # after traction control
        t["brake_filtered_pct"] = p[0x13D] / 2.55     # after ABS
        t["wheel_torque"] = _v(p, 0x140, 4)
        t["energy_recovery"] = _f(p, 0x150)
    return t


def gear_label(g):
    return {0: "R", 15: "N"}.get(g, str(g))


def format_lap(ms):
    if ms is None or ms < 0:
        return "--:--.---"
    return f"{ms // 60000}:{(ms // 1000) % 60:02d}.{ms % 1000:03d}"
