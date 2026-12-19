//! Everything about GT7's telemetry packets: how to ask for them,
//! how to decrypt them, and where each value sits inside the bytes.
//!
//! Field positions come from the community's reverse engineering of the
//! "Simulator Interface" that GT7 sends on the local network.

use crate::salsa20::salsa20_xor;

pub const SEND_PORT: u16 = 33739; // we send the heartbeat to this port on the PS5
pub const RECEIVE_PORT: u16 = 33740; // the PS5 sends telemetry back to this port on our computer

/// The first 32 bytes of "Simulator Interface Packet GT7 ver 0.0".
pub const KEY: &[u8; 32] = b"Simulator Interface Packet GT7 v";
pub const MAGIC: u32 = 0x4737_5330; // the first 4 bytes of every packet once decrypted ("G7S0")

/// Each packet type asks for a different amount of data and uses its own
/// number to build the decryption nonce. "A" is the original, "B" and "~"
/// add more fields at the end (newer GT7 versions).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PacketType {
    A,
    B,
    Tilde,
}

impl PacketType {
    pub const ALL: [PacketType; 3] = [PacketType::A, PacketType::B, PacketType::Tilde];

    pub fn xor(self) -> u32 {
        match self {
            PacketType::A => 0xDEAD_BEAF,
            PacketType::B => 0xDEAD_BEEF,
            PacketType::Tilde => 0x55FA_BB4F,
        }
    }

    pub fn size(self) -> usize {
        match self {
            PacketType::A => 0x128,
            PacketType::B => 0x13C,
            PacketType::Tilde => 0x158,
        }
    }

    /// The letter we send to the PS5 to ask for this type.
    pub fn letter(self) -> &'static str {
        match self {
            PacketType::A => "A",
            PacketType::B => "B",
            PacketType::Tilde => "~",
        }
    }

    pub fn from_letter(s: &str) -> Option<PacketType> {
        PacketType::ALL.into_iter().find(|t| t.letter() == s)
    }
}

/// Returns the packet type and the plain bytes, or None if it does not decrypt.
pub fn decrypt(data: &[u8]) -> Option<(PacketType, Vec<u8>)> {
    if data.len() < 0x44 {
        return None;
    }
    let iv1 = u32_at(data, 0x40);
    // Try the type that matches the size first, then the others.
    let mut order = PacketType::ALL;
    order.sort_by_key(|t| t.size() != data.len());
    for ptype in order {
        let iv2 = iv1 ^ ptype.xor();
        let mut nonce = [0u8; 8];
        nonce[..4].copy_from_slice(&iv2.to_le_bytes());
        nonce[4..].copy_from_slice(&iv1.to_le_bytes());
        let plain = salsa20_xor(KEY, &nonce, data);
        if u32_at(&plain, 0) == MAGIC {
            return Some((ptype, plain));
        }
    }
    None
}

// Small helpers that read little-endian numbers at a byte offset.
fn u32_at(p: &[u8], off: usize) -> u32 {
    u32::from_le_bytes(p[off..off + 4].try_into().unwrap())
}
fn f(p: &[u8], off: usize) -> f64 {
    f32::from_le_bytes(p[off..off + 4].try_into().unwrap()) as f64
}
fn i(p: &[u8], off: usize) -> i32 {
    i32::from_le_bytes(p[off..off + 4].try_into().unwrap())
}
fn h(p: &[u8], off: usize) -> i16 {
    i16::from_le_bytes(p[off..off + 2].try_into().unwrap())
}
fn v<const N: usize>(p: &[u8], off: usize) -> [f64; N] {
    std::array::from_fn(|k| f(p, off + 4 * k))
}

pub const G: f64 = 9.80665; // m/s2 in one G

/// The readable values of one packet.
///
/// Wheel and tyre arrays are always in the order FL, FR, RL, RR.
/// Values marked (B) or (~) are None when the PS5 sent a smaller packet type.
#[derive(Clone, Debug, Default)]
pub struct Telemetry {
    // Driving
    pub speed_kmh: f64,
    pub rpm: f64,
    pub rpm_alert_min: i16, // shift lights start here
    pub rpm_alert_max: i16, // shift lights full here
    pub gear: u8,           // 0 = reverse, 15 = neutral
    pub suggested_gear: u8, // 15 = no suggestion
    pub throttle_pct: f64,
    pub brake_pct: f64,
    pub clutch_pedal: f64,      // 0 to 1
    pub clutch_engagement: f64, // 0 to 1
    pub rpm_after_clutch: f64,
    // Laps and timing
    pub lap: i16,
    pub total_laps: i16,  // 0 in time trial
    pub best_lap_ms: i32, // -1 until a lap is done
    pub last_lap_ms: i32,
    pub time_of_day_ms: i32, // in-game clock
    pub start_position: i16, // only before the start, -1 after
    pub cars_in_race: i16,   // only before the start
    // Fuel and engine
    pub fuel_level: f64,
    pub fuel_capacity: f64,
    pub boost_bar: f64, // sent with +1
    pub oil_pressure_bar: f64,
    pub water_temp_c: f64, // always 85
    pub oil_temp_c: f64,   // always 110
    // Tyres and suspension
    pub tyre_temp_c: [f64; 4],
    pub wheel_rps: [f64; 4], // radians per second, negative = forward
    pub tyre_radius_m: [f64; 4],
    pub suspension_m: [f64; 4],
    pub ride_height_m: f64,
    // Motion and position
    pub position_xyz: [f64; 3],         // meters
    pub velocity_xyz: [f64; 3],         // m/s
    pub rotation_pyr: [f64; 3],         // pitch, yaw, roll, -1 to 1
    pub heading_north: f64,             // 1 = north, 0 = south
    pub angular_velocity_xyz: [f64; 3], // rad/s
    pub road_plane_xyz: [f64; 3],
    pub road_plane_distance: f64,
    // Car
    pub car_id: i32,
    pub gear_ratios: Vec<f64>,
    pub top_speed_gearing_kmh: i16,
    pub transmission_top_speed: f64,
    // Status flags
    pub on_track: bool,
    pub paused: bool,
    pub loading: bool,
    pub in_gear: bool,
    pub has_turbo: bool,
    pub rev_limiter: bool,
    pub handbrake: bool,
    pub lights: bool,
    pub high_beam: bool,
    pub low_beam: bool,
    pub asm_active: bool,
    pub tcs_active: bool,
    // Packet info
    pub packet_id: i32,
    // Type B extras
    pub steering_deg: Option<f64>,
    pub steering_speed: Option<f64>,
    pub g_lateral: Option<f64>,
    pub g_vertical: Option<f64>,
    pub g_longitudinal: Option<f64>,
    // Type ~ extras
    pub throttle_filtered_pct: Option<f64>,
    pub brake_filtered_pct: Option<f64>,
    pub wheel_torque: Option<[f64; 4]>,
    pub energy_recovery: Option<f64>,
}

/// Turns decrypted bytes into readable values.
pub fn parse(p: &[u8]) -> Telemetry {
    let gear_byte = p[0x90];
    let flags = u16::from_le_bytes([p[0x8E], p[0x8F]]);
    let flag = |bit: u16| flags & bit != 0;
    let mut t = Telemetry {
        speed_kmh: f(p, 0x4C) * 3.6, // the game sends meters per second
        rpm: f(p, 0x3C),
        rpm_alert_min: h(p, 0x88),
        rpm_alert_max: h(p, 0x8A),
        gear: gear_byte & 0x0F,
        suggested_gear: gear_byte >> 4,
        throttle_pct: p[0x91] as f64 / 2.55,
        brake_pct: p[0x92] as f64 / 2.55,
        clutch_pedal: f(p, 0xF4),
        clutch_engagement: f(p, 0xF8),
        rpm_after_clutch: f(p, 0xFC),
        lap: h(p, 0x74),
        total_laps: h(p, 0x76),
        best_lap_ms: i(p, 0x78),
        last_lap_ms: i(p, 0x7C),
        time_of_day_ms: i(p, 0x80),
        start_position: h(p, 0x84),
        cars_in_race: h(p, 0x86),
        fuel_level: f(p, 0x44),
        fuel_capacity: f(p, 0x48),
        boost_bar: f(p, 0x50) - 1.0,
        oil_pressure_bar: f(p, 0x54),
        water_temp_c: f(p, 0x58),
        oil_temp_c: f(p, 0x5C),
        tyre_temp_c: v(p, 0x60),
        wheel_rps: v(p, 0xA4),
        tyre_radius_m: v(p, 0xB4),
        suspension_m: v(p, 0xC4),
        ride_height_m: f(p, 0x38),
        position_xyz: v(p, 0x04),
        velocity_xyz: v(p, 0x10),
        rotation_pyr: v(p, 0x1C),
        heading_north: f(p, 0x28),
        angular_velocity_xyz: v(p, 0x2C),
        road_plane_xyz: v(p, 0x94),
        road_plane_distance: f(p, 0xA0),
        car_id: i(p, 0x124),
        gear_ratios: v::<8>(p, 0x104).into_iter().filter(|r| *r > 0.0).collect(),
        top_speed_gearing_kmh: h(p, 0x8C),
        transmission_top_speed: f(p, 0x100),
        on_track: flag(0x0001),
        paused: flag(0x0002),
        loading: flag(0x0004),
        in_gear: flag(0x0008),
        has_turbo: flag(0x0010),
        rev_limiter: flag(0x0020),
        handbrake: flag(0x0040),
        lights: flag(0x0080),
        high_beam: flag(0x0100),
        low_beam: flag(0x0200),
        asm_active: flag(0x0400),
        tcs_active: flag(0x0800),
        packet_id: i(p, 0x70),
        ..Default::default()
    };
    if p.len() >= 0x13C {
        t.steering_deg = Some(f(p, 0x128).to_degrees());
        t.steering_speed = Some(f(p, 0x12C).to_degrees()); // deg/s (community guess)
        t.g_lateral = Some(f(p, 0x130) / G); // sway
        t.g_vertical = Some(f(p, 0x134) / G); // heave
        t.g_longitudinal = Some(f(p, 0x138) / G); // surge: + accelerating, - braking
    }
    if p.len() >= 0x158 {
        t.throttle_filtered_pct = Some(p[0x13C] as f64 / 2.55); // after traction control
        t.brake_filtered_pct = Some(p[0x13D] as f64 / 2.55); // after ABS
        t.wheel_torque = Some(v(p, 0x140));
        t.energy_recovery = Some(f(p, 0x150));
    }
    t
}

pub fn gear_label(g: u8) -> String {
    match g {
        0 => "R".into(),
        15 => "N".into(),
        n => n.to_string(),
    }
}

pub fn format_lap(ms: i32) -> String {
    if ms < 0 {
        return "--:--.---".into();
    }
    format!("{}:{:02}.{:03}", ms / 60000, (ms / 1000) % 60, ms % 1000)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Builds an encrypted packet like the PS5 would send.
    pub fn make_packet(
        ptype: PacketType,
        speed_ms: f32,
        rpm: f32,
        gear: u8,
        throttle: u8,
    ) -> Vec<u8> {
        let mut p = vec![0u8; ptype.size()];
        p[0..4].copy_from_slice(&MAGIC.to_le_bytes());
        p[0x3C..0x40].copy_from_slice(&rpm.to_le_bytes());
        p[0x4C..0x50].copy_from_slice(&speed_ms.to_le_bytes());
        p[0x90] = (4 << 4) | gear;
        p[0x91] = throttle;
        let iv1: u32 = 0x1234_5678;
        let mut nonce = [0u8; 8];
        nonce[..4].copy_from_slice(&(iv1 ^ ptype.xor()).to_le_bytes());
        nonce[4..].copy_from_slice(&iv1.to_le_bytes());
        let mut enc = salsa20_xor(KEY, &nonce, &p);
        enc[0x40..0x44].copy_from_slice(&iv1.to_le_bytes()); // GT7 leaves the IV readable
        enc
    }

    #[test]
    fn decrypt_and_parse_every_type() {
        for ptype in PacketType::ALL {
            let (got, plain) =
                decrypt(&make_packet(ptype, 50.0, 6500.0, 3, 255)).expect("decrypts");
            assert_eq!(got, ptype);
            let t = parse(&plain);
            assert!((t.speed_kmh - 180.0).abs() < 0.01);
            assert_eq!(t.rpm, 6500.0);
            assert_eq!((t.gear, t.suggested_gear), (3, 4));
            assert_eq!(t.throttle_pct.round(), 100.0);
            assert_eq!(t.g_lateral.is_some(), ptype != PacketType::A);
            assert_eq!(t.brake_filtered_pct.is_some(), ptype == PacketType::Tilde);
        }
    }

    #[test]
    fn garbage_is_rejected() {
        // Fixed "random" bytes, so the test is the same every run
        let junk: Vec<u8> = (0..0x128u32)
            .map(|n| (n.wrapping_mul(2_654_435_761) >> 13) as u8)
            .collect();
        assert!(decrypt(&junk).is_none());
        assert!(decrypt(&[0u8; 10]).is_none());
    }

    #[test]
    fn labels() {
        assert_eq!(gear_label(0), "R");
        assert_eq!(gear_label(15), "N");
        assert_eq!(gear_label(4), "4");
        assert_eq!(format_lap(110_809), "1:50.809");
        assert_eq!(format_lap(-1), "--:--.---");
    }
}
