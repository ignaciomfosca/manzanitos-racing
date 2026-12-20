//! The race engineer: compares every lap to your best one.
//!
//! GT7's own screen tells you *what* is happening. This file works out *why*
//! a lap was faster or slower: where on the track you gained or lost time,
//! how each corner went, how hard the tyres and aids worked.
//!
//! How it splits the lap:
//! - Mini-sectors: the lap cut into MINI equal pieces by distance. Each gets a
//!   time, so the map can be colored green (faster) or red (slower).
//! - Sectors: three groups of mini-sectors, like the S1, S2, S3 of real racing.
//! - Corners: found automatically on your best lap, wherever the speed drops
//!   a lot and comes back up.

use std::collections::{HashSet, VecDeque};

use serde::Serialize;

use crate::gt7::Telemetry;

const FRAMES_FOR_TREND: usize = 600; // tyre trend over the last 10 seconds
pub const MINI: usize = 30; // mini-sectors per lap (3 sectors of 10)
pub const SECTORS: usize = 3;
const CORNER_DROP_KMH: f64 = 12.0; // speed must drop this much to count as a corner
const CORNER_LOOK_BACK_M: f64 = 450.0; // how far before the apex braking can start
const CORNER_EXIT_M: f64 = 150.0; // where we measure exit speed, after the apex
const SLIP_FRAMES: u32 = 6; // a lock-up or wheelspin must last this many frames

/// A wheel that turns much slower (lock) or faster (spin) than the car moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Slip {
    Lock,
    Spin,
}

/// Everything we keep for one lap, one entry per game frame.
#[derive(Clone, Debug)]
pub struct LapTrace {
    pub d: Vec<f64>,     // distance, meters
    pub t: Vec<f64>,     // lap time, seconds
    pub v: Vec<f64>,     // speed, km/h
    pub brake: Vec<f64>, // %
}

impl LapTrace {
    fn new() -> LapTrace {
        LapTrace {
            d: vec![0.0],
            t: vec![0.0],
            v: vec![0.0],
            brake: vec![0.0],
        }
    }

    fn add(&mut self, d: f64, t: f64, v: f64, brake: f64) {
        if d <= *self.d.last().unwrap() {
            return; // standing still: keep distance strictly growing
        }
        self.d.push(d);
        self.t.push(t);
        self.v.push(v);
        self.brake.push(brake);
    }

    /// Time this lap needed to reach `d` meters, or None if it never got there.
    fn time_at(&self, d: f64) -> Option<f64> {
        let i = bisect_left(&self.d, d);
        if i == 0 {
            return Some(0.0);
        }
        if i >= self.d.len() {
            return None;
        }
        let (d0, d1) = (self.d[i - 1], self.d[i]);
        Some(self.t[i - 1] + (self.t[i] - self.t[i - 1]) * (d - d0) / (d1 - d0))
    }

    /// Indexes of the samples between two distances.
    fn window(&self, from: f64, to: f64) -> std::ops::Range<usize> {
        bisect_left(&self.d, from)..bisect_right(&self.d, to)
    }

    fn speed_at(&self, d: f64) -> f64 {
        self.v[bisect_left(&self.d, d).min(self.d.len() - 1)]
    }
}

/// First position where `x` could be inserted to keep `xs` sorted (like Python's bisect_left).
pub fn bisect_left(xs: &[f64], x: f64) -> usize {
    xs.partition_point(|&a| a < x)
}

/// Last such position (like Python's bisect_right).
pub fn bisect_right(xs: &[f64], x: f64) -> usize {
    xs.partition_point(|&a| a <= x)
}

/// Spots corners on the reference lap: places where speed dips and recovers.
fn find_corners(r: &LapTrace, length: f64) -> Vec<f64> {
    let step = 5.0;
    let mut samples = Vec::new();
    let mut d = 0.0;
    while d < length {
        samples.push((d, r.speed_at(d)));
        d += step;
    }
    if samples.len() < 20 {
        return vec![];
    }
    let n = samples.len();
    let smooth: Vec<f64> = (0..n)
        .map(|i| {
            let part = &samples[i.saturating_sub(2)..(i + 3).min(n)];
            part.iter().map(|s| s.1).sum::<f64>() / part.len() as f64
        })
        .collect();
    let span = (150.0 / step) as usize;
    let back = (400.0 / step) as usize;
    let mut corners: Vec<f64> = Vec::new();
    for i in 0..n {
        let (lo, hi) = (i.saturating_sub(span), (i + span + 1).min(n));
        if smooth[i] > min_of(&smooth[lo..hi]) {
            continue; // not the slowest point around here
        }
        let before = max_of(&smooth[i.saturating_sub(back)..=i]);
        if before - smooth[i] < CORNER_DROP_KMH {
            continue; // not a big enough drop
        }
        let apex = samples[i].0;
        if corners.last().is_some_and(|last| apex - last < 80.0) {
            continue; // too close to the previous corner
        }
        corners.push(apex);
    }
    corners
}

fn min_of(xs: &[f64]) -> f64 {
    xs.iter().copied().fold(f64::INFINITY, f64::min)
}
fn max_of(xs: &[f64]) -> f64 {
    xs.iter().copied().fold(f64::NEG_INFINITY, f64::max)
}

/// Braking point, slowest speed, exit speed and time for one corner.
#[derive(Clone, Debug, Serialize)]
pub struct CornerNumbers {
    pub brake_m: Option<f64>, // meters before the apex
    pub min_kmh: f64,
    pub exit_kmh: f64,
    pub time: f64,
}

fn corner_numbers(trace: &LapTrace, apex: f64) -> Option<CornerNumbers> {
    let win = trace.window(apex - 100.0, apex + 100.0);
    if win.len() < 5 {
        return None;
    }
    let start = (apex - CORNER_LOOK_BACK_M).max(1.0);
    // The first sample with the lowest speed
    let mut i_min = win.start;
    for i in win {
        if trace.v[i] < trace.v[i_min] {
            i_min = i;
        }
    }
    let brake_d = trace
        .window(start, trace.d[i_min])
        .find(|&i| trace.brake[i] >= 10.0)
        .map(|i| trace.d[i]);
    let t_in = trace.time_at(start)?;
    let t_out = trace.time_at(apex + CORNER_EXIT_M)?;
    Some(CornerNumbers {
        brake_m: brake_d.map(|b| apex - b),
        min_kmh: trace.v[i_min],
        exit_kmh: trace.speed_at(apex + CORNER_EXIT_M),
        time: t_out - t_in,
    })
}

/// One corner of this lap next to the same corner on your best lap.
#[derive(Clone, Debug, Serialize)]
pub struct CornerCompare {
    pub n: usize,
    pub of: usize,
    pub now: CornerNumbers,
    pub best: CornerNumbers,
    pub time_delta: Option<f64>,
    /// positive = braked later (closer to the apex) than on your best lap
    pub brake_later_m: Option<f64>,
    pub min_delta: Option<f64>,
    pub exit_delta: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct CornerDelta {
    pub n: usize,
    pub delta: f64,
}

#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct GPeak {
    pub lateral: f64,
    pub braking: f64,
    pub accel: f64,
}

/// Summary of one full lap, added to the lap history.
#[derive(Clone, Debug, Serialize)]
pub struct LapSummary {
    pub sectors: [Option<f64>; SECTORS],
    pub tcs_pct: Option<f64>,
    pub abs_pct: Option<f64>,
    pub locks: u32,
    pub spins: u32,
    pub g_peak: GPeak,
}

#[derive(Clone, Debug, Serialize)]
pub struct SectorNow {
    pub time: f64,
    pub done: bool,
}

/// What the Engineer screen gets.
#[derive(Clone, Debug, Serialize)]
pub struct EngineerState {
    pub mini_live: Vec<Option<f64>>,
    pub mini_last: Vec<Option<f64>>,
    pub mini_count: usize,
    pub lap_length: Option<f64>,
    pub sectors: Vec<Option<SectorNow>>,
    pub sectors_best_lap: Vec<Option<f64>>,
    pub sectors_best_ever: Vec<Option<f64>>,
    /// best sector times stitched together
    pub theoretical_best: Option<f64>,
    pub consistency: Option<f64>,
    pub average_lap: Option<f64>,
    pub corner: Option<CornerCompare>,
    pub corner_count: usize,
    pub corners: Vec<i64>, // apex distances
    /// How you took each corner on your best lap (the Coach screen's tips)
    pub corner_refs: Vec<CornerNumbers>,
    pub corners_last_lap: Vec<CornerDelta>,
    pub tyre_trend: [Option<f64>; 4], // °C over the last 10 seconds
    pub locks: [u32; 4],
    pub spins: [u32; 4],
    pub tcs_pct: Option<f64>,
    pub abs_pct: Option<f64>,
    pub g_peak: GPeak,
    pub prev_lap: Option<LapSummary>,
}

pub struct Engineer {
    length: Option<f64>,                    // lap length, from the first full lap
    reference: Option<LapTrace>,            // the best lap
    ref_mini: Option<Vec<Option<f64>>>,     // its mini-sector times
    ref_corners: Vec<(f64, CornerNumbers)>, // (apex distance, numbers)
    best_mini: Vec<Option<f64>>,            // best time ever per mini-sector
    best_sector: Vec<Option<f64>>,
    last_mini_delta: Vec<Option<f64>>,
    last_corners: Vec<CornerDelta>, // for the last lap
    lap_ms: Vec<i64>,
    prev_lap: Option<LapSummary>, // summary of the last full lap
    last_corner: Option<CornerCompare>,
    tyre_history: VecDeque<[f64; 4]>,
    // This lap only
    trace: LapTrace,
    corner_done: HashSet<usize>,
    frames: u32,
    tcs_frames: u32,
    brake_frames: u32,
    abs_frames: u32,
    slip_run: [u32; 4],
    locks: [u32; 4],
    spins: [u32; 4],
    g_peak: GPeak,
}

impl Default for Engineer {
    fn default() -> Self {
        Engineer {
            length: None,
            reference: None,
            ref_mini: None,
            ref_corners: vec![],
            best_mini: vec![None; MINI],
            best_sector: vec![None; SECTORS],
            last_mini_delta: vec![None; MINI],
            last_corners: vec![],
            lap_ms: vec![],
            prev_lap: None,
            last_corner: None,
            tyre_history: VecDeque::with_capacity(FRAMES_FOR_TREND),
            trace: LapTrace::new(),
            corner_done: HashSet::new(),
            frames: 0,
            tcs_frames: 0,
            brake_frames: 0,
            abs_frames: 0,
            slip_run: [0; 4],
            locks: [0; 4],
            spins: [0; 4],
            g_peak: GPeak::default(),
        }
    }
}

impl Engineer {
    pub fn new() -> Engineer {
        Engineer::default()
    }

    fn new_lap(&mut self) {
        self.trace = LapTrace::new();
        self.corner_done.clear();
        self.frames = 0;
        self.tcs_frames = 0;
        self.brake_frames = 0;
        self.abs_frames = 0;
        self.slip_run = [0; 4];
        self.locks = [0; 4];
        self.spins = [0; 4];
        self.g_peak = GPeak::default();
    }

    // ---------- every frame ----------
    pub fn frame(
        &mut self,
        t: &Telemetry,
        distance: f64,
        lap_s: f64,
        warnings: &[Option<Slip>; 4],
    ) {
        self.trace.add(distance, lap_s, t.speed_kmh, t.brake_pct);
        self.frames += 1;
        if t.tcs_active {
            self.tcs_frames += 1;
        }
        if t.brake_pct > 10.0 {
            self.brake_frames += 1;
            if t.brake_filtered_pct.is_some_and(|f| f < t.brake_pct - 3.0) {
                self.abs_frames += 1;
            }
        }
        for (i, w) in warnings.iter().enumerate() {
            match w {
                Some(kind) => {
                    self.slip_run[i] += 1;
                    if self.slip_run[i] == SLIP_FRAMES {
                        match kind {
                            Slip::Lock => self.locks[i] += 1,
                            Slip::Spin => self.spins[i] += 1,
                        }
                    }
                }
                None => self.slip_run[i] = 0,
            }
        }
        if let (Some(lat), Some(lon)) = (t.g_lateral, t.g_longitudinal) {
            self.g_peak.lateral = self.g_peak.lateral.max(lat.abs());
            self.g_peak.braking = self.g_peak.braking.max(-lon);
            self.g_peak.accel = self.g_peak.accel.max(lon);
        }
        if self.tyre_history.len() == FRAMES_FOR_TREND {
            self.tyre_history.pop_front();
        }
        self.tyre_history.push_back(t.tyre_temp_c);

        // A corner is judged once we are past its exit
        for n in 0..self.ref_corners.len() {
            let apex = self.ref_corners[n].0;
            if self.corner_done.contains(&n) || distance < apex + CORNER_EXIT_M {
                continue;
            }
            self.corner_done.insert(n);
            if distance > apex + CORNER_EXIT_M + 300.0 {
                continue; // we jumped past it (pause, rewind): skip
            }
            if let Some(nums) = corner_numbers(&self.trace, apex) {
                self.last_corner = Some(self.compare_corner(n, nums));
            }
        }
    }

    fn compare_corner(&self, n: usize, nums: CornerNumbers) -> CornerCompare {
        let best = self.ref_corners[n].1.clone();
        let diff = |a: Option<f64>, b: Option<f64>| Some(a? - b?);
        CornerCompare {
            n: n + 1,
            of: self.ref_corners.len(),
            time_delta: Some(nums.time - best.time),
            brake_later_m: diff(best.brake_m, nums.brake_m),
            min_delta: Some(nums.min_kmh - best.min_kmh),
            exit_delta: Some(nums.exit_kmh - best.exit_kmh),
            now: nums,
            best,
        }
    }

    // ---------- lap end ----------
    /// Time spent in each mini-sector (None where not driven yet).
    fn mini_times(
        &self,
        trace: &LapTrace,
        upto: Option<f64>,
        end_s: Option<f64>,
    ) -> Vec<Option<f64>> {
        let Some(length) = self.length.filter(|l| *l != 0.0) else {
            return vec![None; MINI];
        };
        let step = length / MINI as f64;
        (0..MINI)
            .map(|k| {
                let (d0, d1) = (k as f64 * step, (k + 1) as f64 * step);
                let t1 = if k == MINI - 1 && upto.is_none() {
                    // the last piece ends at the line
                    Some(end_s.unwrap_or(*trace.t.last().unwrap()))
                } else {
                    if upto.is_some_and(|u| d1 > u) {
                        return None;
                    }
                    trace.time_at(d1)
                };
                Some(t1? - trace.time_at(d0)?)
            })
            .collect()
    }

    pub fn finish_lap(&mut self, ms: i64, valid: bool) -> Option<LapSummary> {
        let mut summary = None;
        if valid {
            if self.length.is_none() {
                self.length = Some(*self.trace.d.last().unwrap());
            }
            let trace = std::mem::replace(&mut self.trace, LapTrace::new());
            let mini = self.mini_times(&trace, None, Some(ms as f64 / 1000.0));
            let per = MINI / SECTORS;
            let sectors: [Option<f64>; SECTORS] =
                std::array::from_fn(|s| sum(&mini[s * per..(s + 1) * per]));
            self.last_mini_delta = match &self.ref_mini {
                Some(r) => mini
                    .iter()
                    .zip(r)
                    .map(|(a, b)| Some((*a)? - (*b)?))
                    .collect(),
                None => vec![None; MINI],
            };
            self.last_corners = self
                .ref_corners
                .iter()
                .enumerate()
                .filter_map(|(n, (apex, r))| {
                    corner_numbers(&trace, *apex).map(|c| CornerDelta {
                        n: n + 1,
                        delta: c.time - r.time,
                    })
                })
                .collect();
            for (b, m) in self.best_mini.iter_mut().zip(&mini) {
                *b = min_opt(*b, *m);
            }
            for (b, s) in self.best_sector.iter_mut().zip(sectors) {
                *b = min_opt(*b, s);
            }
            self.lap_ms.push(ms);
            let earlier = &self.lap_ms[..self.lap_ms.len() - 1];
            let is_best =
                self.reference.is_none() || ms < earlier.iter().copied().min().unwrap_or(ms + 1);
            if is_best {
                let length = self.length.unwrap();
                self.ref_corners = find_corners(&trace, length)
                    .into_iter()
                    .filter_map(|a| corner_numbers(&trace, a).map(|c| (a, c)))
                    .collect();
                self.reference = Some(trace);
                self.ref_mini = Some(mini);
            }
            let s = LapSummary {
                sectors,
                tcs_pct: pct(self.tcs_frames, self.frames),
                abs_pct: pct(self.abs_frames, self.brake_frames),
                locks: self.locks.iter().sum(),
                spins: self.spins.iter().sum(),
                g_peak: self.g_peak,
            };
            self.prev_lap = Some(s.clone());
            summary = Some(s);
        }
        self.new_lap();
        summary
    }

    /// GT7's exact lap time arrived: use it instead of our frame count.
    pub fn set_last_lap_ms(&mut self, ms: i64) {
        if let Some(last) = self.lap_ms.last_mut() {
            *last = ms;
        }
    }

    // ---------- what the page gets ----------
    pub fn state(&self, distance: f64, lap_s: f64, brake_filtered_known: bool) -> EngineerState {
        let cur = self.mini_times(&self.trace, Some(distance), None);
        let live_delta: Vec<Option<f64>> = match &self.ref_mini {
            Some(r) => cur
                .iter()
                .zip(r)
                .map(|(a, b)| Some((*a)? - (*b)?))
                .collect(),
            None => vec![None; MINI],
        };

        // Sector times this lap: done ones, and the running one
        let per = MINI / SECTORS;
        let length = self.length.unwrap_or(0.0);
        let step = length / MINI as f64;
        let sectors = (0..SECTORS)
            .map(|s| {
                let part = &cur[s * per..(s + 1) * per];
                if let Some(time) = sum(part) {
                    Some(SectorNow { time, done: true })
                } else if length != 0.0 && distance >= (s * per) as f64 * step {
                    let start = self.trace.time_at((s * per) as f64 * step).unwrap_or(0.0);
                    Some(SectorNow {
                        time: lap_s - start,
                        done: false,
                    })
                } else {
                    None
                }
            })
            .collect();
        let sectors_best_lap = match &self.ref_mini {
            Some(r) => (0..SECTORS)
                .map(|s| sum(&r[s * per..(s + 1) * per]))
                .collect(),
            None => vec![None; SECTORS],
        };

        // Laps within 7 % of your best count for consistency and average
        let best_ms = self.lap_ms.iter().copied().min();
        let valid: Vec<f64> = self
            .lap_ms
            .iter()
            .filter(|&&m| best_ms.is_some_and(|b| m as f64 <= b as f64 * 1.07))
            .map(|&m| m as f64)
            .collect();
        let mut trend = [None; 4];
        if self.tyre_history.len() == FRAMES_FOR_TREND {
            let (old, new) = (
                self.tyre_history.front().unwrap(),
                self.tyre_history.back().unwrap(),
            );
            trend = std::array::from_fn(|i| Some(new[i] - old[i]));
        }
        let best_ever_sum = sum(&self.best_sector).filter(|s| *s != 0.0);

        let mut corners_last_lap = self.last_corners.clone();
        // Biggest time loss first (a stable sort keeps lap order for ties)
        corners_last_lap.sort_by(|a, b| b.delta.total_cmp(&a.delta));
        corners_last_lap.truncate(4);

        EngineerState {
            mini_live: live_delta,
            mini_last: self.last_mini_delta.clone(),
            mini_count: MINI,
            lap_length: self.length,
            sectors,
            sectors_best_lap,
            sectors_best_ever: self.best_sector.clone(),
            theoretical_best: match (best_ever_sum, best_ms) {
                (Some(s), Some(b)) => Some(s.min(b as f64 / 1000.0)),
                _ => None,
            },
            consistency: (valid.len() >= 2).then(|| pstdev(&valid) / 1000.0),
            average_lap: (!valid.is_empty()).then(|| mean(&valid) / 1000.0),
            corner: self.last_corner.clone(),
            corner_count: self.ref_corners.len(),
            corners: self
                .ref_corners
                .iter()
                .map(|(a, _)| a.round_ties_even() as i64)
                .collect(),
            corner_refs: self.ref_corners.iter().map(|(_, c)| c.clone()).collect(),
            corners_last_lap,
            tyre_trend: trend,
            locks: self.locks,
            spins: self.spins,
            tcs_pct: pct(self.tcs_frames, self.frames),
            abs_pct: if brake_filtered_known {
                pct(self.abs_frames, self.brake_frames)
            } else {
                None
            },
            g_peak: self.g_peak,
            prev_lap: self.prev_lap.clone(),
        }
    }
}

/// Percentage with one decimal, or None when there is nothing to count.
fn pct(a: u32, b: u32) -> Option<f64> {
    (b != 0).then(|| (1000.0 * a as f64 / b as f64).round_ties_even() / 10.0)
}

/// Sum of all values, or None if any is missing.
fn sum(xs: &[Option<f64>]) -> Option<f64> {
    xs.iter().copied().sum()
}

fn min_opt(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    match (a, b) {
        (None, x) | (x, None) => x,
        (Some(a), Some(b)) => Some(a.min(b)),
    }
}

fn mean(xs: &[f64]) -> f64 {
    xs.iter().sum::<f64>() / xs.len() as f64
}

/// Population standard deviation: how far laps are from the average.
fn pstdev(xs: &[f64]) -> f64 {
    let m = mean(xs);
    (xs.iter().map(|x| (x - m).powi(2)).sum::<f64>() / xs.len() as f64).sqrt()
}
