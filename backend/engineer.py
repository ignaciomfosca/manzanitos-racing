"""The race engineer: compares every lap to your best one.

GT7's own screen tells you *what* is happening. This file works out *why*
a lap was faster or slower: where on the track you gained or lost time,
how each corner went, how hard the tyres and aids worked.

How it splits the lap:
- Mini-sectors: the lap cut into MINI equal pieces by distance. Each gets a
  time, so the map can be colored green (faster) or red (slower).
- Sectors: three groups of mini-sectors, like the S1, S2, S3 of real racing.
- Corners: found automatically on your best lap, wherever the speed drops
  a lot and comes back up.
"""
import bisect
import statistics
from collections import deque

FRAMES_FOR_TREND = 600    # tyre trend over the last 10 seconds
MINI = 30                 # mini-sectors per lap (3 sectors of 10)
SECTORS = 3
CORNER_DROP_KMH = 12      # speed must drop this much to count as a corner
CORNER_LOOK_BACK_M = 450  # how far before the apex braking can start
CORNER_EXIT_M = 150       # where we measure exit speed, after the apex
SLIP_FRAMES = 6           # a lock-up or wheelspin must last this many frames


class LapTrace:
    """Everything we keep for one lap, one entry per game frame."""

    def __init__(self):
        self.d = [0.0]       # distance, meters
        self.t = [0.0]       # lap time, seconds
        self.v = [0.0]       # speed, km/h
        self.brake = [0.0]   # %

    def add(self, d, t, v, brake):
        if d <= self.d[-1]:
            return  # standing still: keep distance strictly growing
        self.d.append(d)
        self.t.append(t)
        self.v.append(v)
        self.brake.append(brake)

    def time_at(self, d):
        i = bisect.bisect_left(self.d, d)
        if i <= 0:
            return 0.0
        if i >= len(self.d):
            return None
        d0, d1 = self.d[i - 1], self.d[i]
        return self.t[i - 1] + (self.t[i] - self.t[i - 1]) * (d - d0) / (d1 - d0)

    def window(self, d_from, d_to):
        a = bisect.bisect_left(self.d, d_from)
        b = bisect.bisect_right(self.d, d_to)
        return range(a, b)

    def speed_at(self, d):
        i = min(bisect.bisect_left(self.d, d), len(self.d) - 1)
        return self.v[i]


def find_corners(ref, length):
    """Spots corners on the reference lap: places where speed dips and recovers."""
    step = 5.0
    samples = []
    d = 0.0
    while d < length:
        samples.append((d, ref.speed_at(d)))
        d += step
    if len(samples) < 20:
        return []
    speeds = [s for _, s in samples]
    smooth = [sum(speeds[max(0, i - 2):i + 3]) / len(speeds[max(0, i - 2):i + 3]) for i in range(len(speeds))]
    span = int(150 / step)
    back = int(400 / step)
    corners = []
    for i in range(len(smooth)):
        lo, hi = max(0, i - span), min(len(smooth), i + span + 1)
        if smooth[i] > min(smooth[lo:hi]):
            continue
        before = max(smooth[max(0, i - back):i + 1])
        if before - smooth[i] < CORNER_DROP_KMH:
            continue
        apex = samples[i][0]
        if corners and apex - corners[-1] < 80:
            continue
        corners.append(apex)
    return corners


def corner_numbers(trace, apex):
    """Braking point, slowest speed, exit speed and time for one corner."""
    win = trace.window(apex - 100, apex + 100)
    if len(win) < 5:
        return None
    start = max(apex - CORNER_LOOK_BACK_M, 1.0)
    i_min = min(win, key=lambda i: trace.v[i])
    brake_d = None
    for i in trace.window(start, trace.d[i_min]):
        if trace.brake[i] >= 10:
            brake_d = trace.d[i]
            break
    t_in = trace.time_at(start)
    t_out = trace.time_at(apex + CORNER_EXIT_M)
    if t_in is None or t_out is None:
        return None
    return {
        "brake_m": None if brake_d is None else apex - brake_d,  # meters before the apex
        "min_kmh": trace.v[i_min],
        "exit_kmh": trace.speed_at(apex + CORNER_EXIT_M),
        "time": t_out - t_in,
    }


class Engineer:
    def __init__(self):
        self.reset()

    def reset(self):
        self.length = None        # lap length, from the first full lap
        self.ref = None           # LapTrace of the best lap
        self.ref_mini = None      # its mini-sector times
        self.ref_corners = []     # [(apex distance, numbers)]
        self.best_mini = [None] * MINI   # best time ever per mini-sector
        self.best_sector = [None] * SECTORS
        self.last_mini_delta = [None] * MINI
        self.last_corners = []    # [{"n", "delta"}] for the last lap
        self.lap_ms = []
        self.prev_lap = None      # summary of the last full lap
        self.last_corner = None
        self.tyre_history = deque(maxlen=FRAMES_FOR_TREND)
        self._new_lap()

    def _new_lap(self):
        self.trace = LapTrace()
        self.corner_done = set()
        self.frames = 0
        self.tcs_frames = 0
        self.brake_frames = 0
        self.abs_frames = 0
        self.slip_run = [0, 0, 0, 0]
        self.locks = [0, 0, 0, 0]
        self.spins = [0, 0, 0, 0]
        self.g_peak = {"lateral": 0.0, "braking": 0.0, "accel": 0.0}

    # ---------- every frame ----------
    def frame(self, t, distance, lap_s, warnings):
        self.trace.add(distance, lap_s, t["speed_kmh"], t["brake_pct"])
        self.frames += 1
        if t["tcs_active"]:
            self.tcs_frames += 1
        if t["brake_pct"] > 10:
            self.brake_frames += 1
            if t["brake_filtered_pct"] is not None and t["brake_filtered_pct"] < t["brake_pct"] - 3:
                self.abs_frames += 1
        for i, w in enumerate(warnings):
            if w:
                self.slip_run[i] += 1
                if self.slip_run[i] == SLIP_FRAMES:
                    (self.locks if w == "lock" else self.spins)[i] += 1
            else:
                self.slip_run[i] = 0
        if t["g_lateral"] is not None:
            self.g_peak["lateral"] = max(self.g_peak["lateral"], abs(t["g_lateral"]))
            self.g_peak["braking"] = max(self.g_peak["braking"], -t["g_longitudinal"])
            self.g_peak["accel"] = max(self.g_peak["accel"], t["g_longitudinal"])
        self.tyre_history.append(list(t["tyre_temp_c"]))

        # A corner is judged once we are past its exit
        for n, (apex, ref_nums) in enumerate(self.ref_corners):
            if n in self.corner_done or distance < apex + CORNER_EXIT_M:
                continue
            self.corner_done.add(n)
            if distance > apex + CORNER_EXIT_M + 300:
                continue  # we jumped past it (pause, rewind): skip
            nums = corner_numbers(self.trace, apex)
            if nums:
                self.last_corner = self._compare_corner(n, nums, ref_nums)

    def _compare_corner(self, n, nums, ref):
        def diff(a, b):
            return None if a is None or b is None else a - b
        return {
            "n": n + 1, "of": len(self.ref_corners),
            "now": nums, "best": ref,
            "time_delta": diff(nums["time"], ref["time"]),
            # positive = braked later (closer to the apex) than on your best lap
            "brake_later_m": diff(ref["brake_m"], nums["brake_m"]),
            "min_delta": diff(nums["min_kmh"], ref["min_kmh"]),
            "exit_delta": diff(nums["exit_kmh"], ref["exit_kmh"]),
        }

    # ---------- lap end ----------
    def mini_times(self, trace, upto=None, end_s=None):
        """Time spent in each mini-sector (None where not driven yet)."""
        if not self.length:
            return [None] * MINI
        step = self.length / MINI
        out = []
        for k in range(MINI):
            d0, d1 = k * step, (k + 1) * step
            if k == MINI - 1 and upto is None:
                t1 = end_s if end_s is not None else trace.t[-1]  # the last piece ends at the line
            else:
                if upto is not None and d1 > upto:
                    out.append(None)
                    continue
                t1 = trace.time_at(d1)
            t0 = trace.time_at(d0)
            out.append(None if t0 is None or t1 is None else t1 - t0)
        return out

    def finish_lap(self, ms, valid):
        trace = self.trace
        summary = None
        if valid:
            if self.length is None:
                self.length = trace.d[-1]
            mini = self.mini_times(trace, end_s=ms / 1000)
            sectors = [_sum(mini[s * MINI // SECTORS:(s + 1) * MINI // SECTORS]) for s in range(SECTORS)]
            self.last_mini_delta = (
                [None if a is None or b is None else a - b for a, b in zip(mini, self.ref_mini)]
                if self.ref_mini else [None] * MINI)
            self.last_corners = []
            for n, (apex, ref_nums) in enumerate(self.ref_corners):
                nums = corner_numbers(trace, apex)
                if nums:
                    self.last_corners.append({"n": n + 1, "delta": nums["time"] - ref_nums["time"]})
            self.best_mini = [_min(a, b) for a, b in zip(self.best_mini, mini)]
            self.best_sector = [_min(a, b) for a, b in zip(self.best_sector, sectors)]
            self.lap_ms.append(ms)
            is_best = self.ref is None or ms < min(self.lap_ms[:-1] or [ms + 1])
            if is_best:
                self.ref, self.ref_mini = trace, mini
                self.ref_corners = [(a, c) for a in find_corners(trace, self.length)
                                    for c in [corner_numbers(trace, a)] if c]
            summary = {
                "sectors": sectors,
                "tcs_pct": self._pct(self.tcs_frames, self.frames),
                "abs_pct": self._pct(self.abs_frames, self.brake_frames),
                "locks": sum(self.locks), "spins": sum(self.spins),
                "g_peak": dict(self.g_peak),
            }
            self.prev_lap = summary
        self._new_lap()
        return summary

    def set_last_lap_ms(self, ms):
        """GT7's exact lap time arrived: use it instead of our frame count."""
        if self.lap_ms:
            self.lap_ms[-1] = ms

    @staticmethod
    def _pct(a, b):
        return round(100 * a / b, 1) if b else None

    # ---------- what the page gets ----------
    def state(self, distance, lap_s, brake_filtered_known):
        cur = self.mini_times(self.trace, upto=distance) if self.length else [None] * MINI
        live_delta = [None if a is None or b is None else a - b
                      for a, b in zip(cur, self.ref_mini or [None] * MINI)]

        # Sector times this lap: done ones, and the running one
        sectors = []
        per = MINI // SECTORS
        step = (self.length or 0) / MINI
        for s in range(SECTORS):
            part = cur[s * per:(s + 1) * per]
            if all(x is not None for x in part):
                sectors.append({"time": sum(part), "done": True})
            elif self.length and distance >= s * per * step:
                start = self.trace.time_at(s * per * step) or 0.0
                sectors.append({"time": lap_s - start, "done": False})
            else:
                sectors.append(None)
        ref_sectors = ([_sum(self.ref_mini[s * per:(s + 1) * per]) for s in range(SECTORS)]
                       if self.ref_mini else [None] * SECTORS)

        valid = [m for m in self.lap_ms if self.lap_ms and m <= min(self.lap_ms) * 1.07]
        trend = [None] * 4
        if len(self.tyre_history) == self.tyre_history.maxlen:
            old, new = self.tyre_history[0], self.tyre_history[-1]
            trend = [n - o for n, o in zip(new, old)]

        return {
            "mini_live": live_delta,
            "mini_last": self.last_mini_delta,
            "mini_count": MINI,
            "lap_length": self.length,
            "sectors": sectors,
            "sectors_best_lap": ref_sectors,
            "sectors_best_ever": self.best_sector,
            # best sector times stitched together
            "theoretical_best": (min(_sum(self.best_sector), min(self.lap_ms) / 1000)
                                 if self.lap_ms and _sum(self.best_sector) else None),
            "consistency": statistics.pstdev(valid) / 1000 if len(valid) >= 2 else None,
            "average_lap": statistics.mean(valid) / 1000 if valid else None,
            "corner": self.last_corner,
            "corner_count": len(self.ref_corners),
            "corners": [round(a) for a, _ in self.ref_corners],  # apex distances
            "corners_last_lap": sorted(self.last_corners, key=lambda c: -c["delta"])[:4],
            "tyre_trend": trend,  # °C over the last 10 seconds
            "locks": self.locks, "spins": self.spins,
            "tcs_pct": self._pct(self.tcs_frames, self.frames),
            "abs_pct": self._pct(self.abs_frames, self.brake_frames) if brake_filtered_known else None,
            "g_peak": self.g_peak,
            "prev_lap": self.prev_lap,
        }


def _sum(xs):
    return None if any(x is None for x in xs) else sum(xs)


def _min(a, b):
    if a is None:
        return b
    if b is None:
        return a
    return min(a, b)
