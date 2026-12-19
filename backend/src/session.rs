//! Turns the stream of raw packets into what the dashboard shows.
//!
//! GT7 only sends "now" values plus last and best lap. Everything that needs
//! memory lives here: the running lap clock, the live delta to your best lap,
//! the lap history, the track map, fuel per lap and wheel slip.

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::Serialize;

use crate::engineer::{bisect_left, Engineer, EngineerState, LapSummary, Slip};
use crate::gt7::{PacketType, Telemetry};

const FPS: f64 = 60.0; // GT7 sends one packet per game frame
const MAP_STEP_M: f64 = 4.0; // keep one track map point every 4 meters
const LOCK_SLIP: f64 = 0.20; // wheel 20 % slower than the car while braking = lock-up
const SPIN_SLIP: f64 = 0.15; // driven wheel 15 % faster than the car = wheelspin

/// Car names by GT7 car id, from data/cars.csv (built into the program).
fn car_names() -> &'static HashMap<i32, (String, String)> {
    static NAMES: OnceLock<HashMap<i32, (String, String)>> = OnceLock::new();
    NAMES.get_or_init(|| {
        include_str!("../data/cars.csv")
            .lines()
            .skip(1) // header: id,maker,name
            .filter_map(|line| {
                let mut cols = line.trim_end_matches('\r').splitn(3, ',');
                let id = cols.next()?.parse().ok()?;
                Some((id, (cols.next()?.to_string(), cols.next()?.to_string())))
            })
            .collect()
    })
}

/// Python-style rounding to a number of decimals (halves go to the even digit).
fn round_to(x: f64, decimals: i32) -> f64 {
    let k = 10f64.powi(decimals);
    (x * k).round_ties_even() / k
}

/// Wheel slip per wheel (0.1 = 10 % faster than the car) and lock/spin flags.
pub fn slip_warnings(t: &Telemetry) -> ([Option<f64>; 4], [Option<Slip>; 4]) {
    let speed_ms = t.speed_kmh / 3.6;
    let mut slip = [None; 4];
    if speed_ms > 5.0 {
        slip =
            std::array::from_fn(|i| Some((-t.wheel_rps[i] * t.tyre_radius_m[i]) / speed_ms - 1.0));
    }
    let braking = t.brake_pct > 5.0;
    let warnings = slip.map(|s| match s {
        Some(s) if braking && s < -LOCK_SLIP => Some(Slip::Lock),
        Some(s) if !braking && s > SPIN_SLIP => Some(Slip::Spin),
        _ => None,
    });
    (slip, warnings)
}

/// Distance and time samples for one lap, for the live delta.
#[derive(Clone, Debug, Default)]
struct Lap {
    distance: Vec<f64>,
    time: Vec<f64>,
    points: Vec<[f64; 3]>, // track map points (x, z, distance)
    fuel_start: Option<f64>,
}

impl Lap {
    fn new() -> Lap {
        Lap {
            distance: vec![0.0],
            time: vec![0.0],
            ..Default::default()
        }
    }

    fn add(&mut self, distance: f64, seconds: f64, x: f64, z: f64) {
        self.distance.push(distance);
        self.time.push(seconds);
        let far_enough = match self.points.last() {
            None => true,
            Some(p) => (p[0] - x).hypot(p[1] - z) >= MAP_STEP_M,
        };
        if far_enough {
            self.points
                .push([round_to(x, 1), round_to(z, 1), round_to(distance, 1)]);
        }
    }

    /// Time this lap needed to reach `distance` meters (linear interpolation).
    fn time_at(&self, distance: f64) -> Option<f64> {
        let i = bisect_left(&self.distance, distance);
        if i == 0 {
            return Some(0.0);
        }
        if i >= self.distance.len() {
            return None;
        }
        let (d0, d1) = (self.distance[i - 1], self.distance[i]);
        let (t0, t1) = (self.time[i - 1], self.time[i]);
        let gap = if d1 - d0 == 0.0 { 1.0 } else { d1 - d0 };
        Some(t0 + (t1 - t0) * (distance - d0) / gap)
    }
}

/// One finished lap in the history.
#[derive(Clone, Debug, Serialize)]
pub struct LapRecord {
    pub lap: i16,
    pub ms: i64,
    pub fuel: Option<f64>,
    #[serde(flatten)]
    pub summary: Option<LapSummary>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Car {
    pub id: i32,
    pub maker: String,
    pub name: String,
}

/// Everything the dashboard page gets, about 60 times a second.
#[derive(Clone, Debug, Serialize)]
pub struct State {
    pub packet_type: &'static str,
    pub car: Car,
    pub on_track: bool,
    pub paused: bool,
    pub loading: bool,
    pub speed: f64,
    pub rpm: f64,
    pub rpm_alert: [i16; 2],
    pub gear: u8,
    pub suggested_gear: u8,
    pub in_gear: bool,
    pub throttle: f64,
    pub brake: f64,
    pub throttle_f: Option<f64>,
    pub brake_f: Option<f64>,
    pub rev_limiter: bool,
    pub tcs: bool,
    pub asm: bool,
    pub has_turbo: bool,
    pub boost: f64,
    pub g: Option<[f64; 2]>,
    pub steering: Option<f64>,
    pub tyre_temp: [f64; 4],
    pub slip: [Option<f64>; 4],
    pub slip_warning: [Option<Slip>; 4],
    pub fuel: f64,
    pub fuel_capacity: f64,
    pub fuel_per_lap: Option<f64>,
    pub fuel_laps: Option<f64>,
    pub lap: i16,
    pub total_laps: i16,
    pub laps_left: Option<i32>,
    pub lap_time: f64,
    pub last_ms: Option<i32>,
    pub best_ms: Option<i32>,
    pub delta: Option<f64>,
    pub predicted: Option<f64>,
    pub laps: Vec<LapRecord>,
    pub top_speed: f64,
    pub pos: [f64; 2],
    pub track_version: u32,
    pub distance: f64,
    pub engineer: EngineerState,
}

/// The track map, sent to the page when it changes.
#[derive(Clone, Debug, Serialize)]
pub struct Track {
    pub version: u32,
    pub points: Vec<[f64; 3]>,
}

#[derive(Default)]
pub struct Session {
    lap_no: Option<i16>,
    lap: Lap,
    frames: u32, // frames driven in the current lap
    distance: f64,
    best_ref: Option<Lap>, // the best lap, for the delta and the map
    best_ref_ms: Option<i64>,
    pub laps: Vec<LapRecord>,
    last_game_ms: Option<i32>,
    top_speed: f64,
    pub track_version: u32,
    fuel_per_lap: Vec<f64>,
    last_packet_id: Option<i32>,
    engineer: Engineer,
    proj_idx: usize,
}

impl Session {
    pub fn new() -> Session {
        Session {
            lap: Lap::new(),
            ..Default::default()
        }
    }

    pub fn reset(&mut self) {
        *self = Session::new();
    }

    /// Map points of the reference (best) lap.
    pub fn track_points(&self) -> &[[f64; 3]] {
        self.best_ref.as_ref().map_or(&[], |l| &l.points)
    }

    pub fn track(&self) -> Track {
        Track {
            version: self.track_version,
            points: self.track_points().to_vec(),
        }
    }

    pub fn best_ref_ms(&self) -> Option<i64> {
        self.best_ref_ms
    }

    /// Feed one parsed packet. Returns the state for the dashboard.
    pub fn update(&mut self, t: &Telemetry, packet_type: PacketType) -> State {
        let mut new_lap = self.lap_no.is_some_and(|n| t.lap != n);
        if self.lap_no.is_some_and(|n| t.lap < n) {
            self.reset(); // race restarted
            new_lap = false;
        }
        if new_lap {
            self.finish_lap(t);
        }
        self.lap_no = Some(t.lap);

        // Count game frames, so the clock also works in a replay and stops on pause
        let mut step = 1;
        if let Some(last) = self.last_packet_id {
            step = (t.packet_id as i64 - last as i64).clamp(0, 30) as u32;
        }
        self.last_packet_id = Some(t.packet_id);
        let driving = t.on_track && !t.paused && !t.loading;
        if driving && t.lap > 0 {
            self.frames += step;
            let (x, z) = (t.position_xyz[0], t.position_xyz[2]);
            let guess = self.distance + t.speed_kmh / 3.6 * step as f64 / FPS;
            // Once we know the track, measure distance by where the car is on it,
            // so every lap uses the same ruler even if you take a different line
            let d = if self.track_points().is_empty() {
                guess
            } else {
                self.project(x, z, guess)
            };
            self.distance = self.distance.max(d);
            let lap_s = self.frames as f64 / FPS;
            self.lap.add(self.distance, lap_s, x, z);
            self.engineer
                .frame(t, self.distance, lap_s, &slip_warnings(t).1);
            if self.lap.fuel_start.is_none() {
                self.lap.fuel_start = Some(t.fuel_level);
            }
        }
        self.top_speed = self.top_speed.max(t.speed_kmh);

        // GT7's own lap time is exact: use it once it arrives
        match self.last_game_ms {
            None => self.last_game_ms = Some(t.last_lap_ms),
            Some(prev) if t.last_lap_ms != prev && t.last_lap_ms > 0 => {
                self.last_game_ms = Some(t.last_lap_ms);
                if let Some(last) = self.laps.last_mut() {
                    last.ms = t.last_lap_ms as i64;
                    self.engineer.set_last_lap_ms(t.last_lap_ms as i64);
                }
            }
            _ => {}
        }

        self.state(t, packet_type)
    }

    /// Distance along the reference lap of the point closest to (x, z).
    fn project(&mut self, x: f64, z: f64, guess: f64) -> f64 {
        let pts = self.track_points();
        let lo = self.proj_idx.saturating_sub(3);
        let hi = (pts.len() - 1).min(self.proj_idx + 60);
        let mut best: Option<(f64, usize, f64)> = None; // (gap², segment, distance)
        for i in lo..hi {
            let ([x0, z0, d0], [x1, z1, d1]) = (pts[i], pts[i + 1]);
            let (dx, dz) = (x1 - x0, z1 - z0);
            let seg = if dx * dx + dz * dz == 0.0 {
                1e-9
            } else {
                dx * dx + dz * dz
            };
            let u = (((x - x0) * dx + (z - z0) * dz) / seg).clamp(0.0, 1.0);
            let (px, pz) = (x0 + u * dx, z0 + u * dz);
            let gap = (x - px).powi(2) + (z - pz).powi(2);
            if best.is_none_or(|b| gap < b.0) {
                best = Some((gap, i, d0 + u * (d1 - d0)));
            }
        }
        match best {
            Some((gap, i, d)) if gap <= 30.0 * 30.0 => {
                self.proj_idx = i;
                d
            }
            _ => guess, // off the usual line (or rewound): fall back to speed
        }
    }

    fn finish_lap(&mut self, t: &Telemetry) {
        let lap = std::mem::replace(&mut self.lap, Lap::new());
        let ms = (self.frames as f64 / FPS * 1000.0).round_ties_even() as i64;
        let fuel_used = lap
            .fuel_start
            .map(|start| round_to(start - t.fuel_level, 2));
        // Only complete laps count: skip the out lap (lap 0) and tiny laps
        let lap_no = self.lap_no.unwrap_or(0);
        let valid = lap_no > 0 && self.distance > 500.0;
        let summary = self.engineer.finish_lap(ms, valid);
        if valid {
            self.laps.push(LapRecord {
                lap: lap_no,
                ms,
                fuel: fuel_used,
                summary,
            });
            if let Some(f) = fuel_used.filter(|f| *f > 0.0) {
                self.fuel_per_lap.push(f);
            }
            if self.best_ref_ms.is_none_or(|best| ms < best) {
                self.best_ref = Some(lap);
                self.best_ref_ms = Some(ms);
                self.track_version += 1;
            }
        }
        self.frames = 0;
        self.distance = 0.0;
        self.proj_idx = 0;
    }

    fn state(&self, t: &Telemetry, packet_type: PacketType) -> State {
        let lap_s = self.frames as f64 / FPS;
        let (mut delta, mut predicted) = (None, None);
        if let Some(best) = self.best_ref.as_ref().filter(|_| self.distance > 50.0) {
            if let Some(r) = best.time_at(self.distance) {
                delta = Some(lap_s - r);
                predicted = Some(self.best_ref_ms.unwrap_or(0) as f64 / 1000.0 + (lap_s - r));
            }
        }

        let (slip, slip_warning) = slip_warnings(t);
        let (maker, name) = car_names()
            .get(&t.car_id)
            .cloned()
            .unwrap_or_else(|| (String::new(), format!("Car #{}", t.car_id)));
        let recent = &self.fuel_per_lap[self.fuel_per_lap.len().saturating_sub(5)..];
        let avg_fuel =
            (!recent.is_empty()).then(|| recent.iter().sum::<f64>() / recent.len() as f64);

        State {
            packet_type: packet_type.letter(),
            car: Car {
                id: t.car_id,
                maker,
                name,
            },
            on_track: t.on_track,
            paused: t.paused,
            loading: t.loading,
            speed: t.speed_kmh,
            rpm: t.rpm,
            rpm_alert: [t.rpm_alert_min, t.rpm_alert_max],
            gear: t.gear,
            suggested_gear: t.suggested_gear,
            in_gear: t.in_gear,
            throttle: t.throttle_pct,
            brake: t.brake_pct,
            throttle_f: t.throttle_filtered_pct,
            brake_f: t.brake_filtered_pct,
            rev_limiter: t.rev_limiter,
            tcs: t.tcs_active,
            asm: t.asm_active,
            has_turbo: t.has_turbo,
            boost: t.boost_bar,
            g: t.g_lateral
                .zip(t.g_longitudinal)
                .map(|(lat, lon)| [lat, lon]),
            steering: t.steering_deg,
            tyre_temp: t.tyre_temp_c,
            slip,
            slip_warning,
            fuel: t.fuel_level,
            fuel_capacity: t.fuel_capacity,
            fuel_per_lap: avg_fuel,
            fuel_laps: avg_fuel.filter(|a| *a != 0.0).map(|a| t.fuel_level / a),
            lap: t.lap,
            total_laps: t.total_laps,
            laps_left: (t.total_laps > 0).then(|| t.total_laps as i32 - t.lap as i32 + 1),
            lap_time: lap_s,
            last_ms: (t.last_lap_ms > 0).then_some(t.last_lap_ms),
            best_ms: (t.best_lap_ms > 0).then_some(t.best_lap_ms),
            delta,
            predicted,
            laps: self.laps[self.laps.len().saturating_sub(12)..].to_vec(),
            top_speed: self.top_speed,
            pos: [t.position_xyz[0], t.position_xyz[2]],
            track_version: self.track_version,
            distance: self.distance,
            engineer: self
                .engineer
                .state(self.distance, lap_s, t.brake_filtered_pct.is_some()),
        }
    }
}
