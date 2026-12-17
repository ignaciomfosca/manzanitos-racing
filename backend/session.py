"""Turns the stream of raw packets into what the dashboard shows.

GT7 only sends "now" values plus last and best lap. Everything that needs
memory lives here: the running lap clock, the live delta to your best lap,
the lap history, the track map, fuel per lap and wheel slip.
"""
import bisect
import csv
import math
import os

FPS = 60.0           # GT7 sends one packet per game frame
MAP_STEP_M = 4.0     # keep one track map point every 4 meters
SLIP_WARNING = 0.12  # 12 % slower or faster than the car = lock-up or wheelspin


def load_car_names():
    path = os.path.join(os.path.dirname(__file__), "data", "cars.csv")
    names = {}
    try:
        with open(path, newline="", encoding="utf-8") as f:
            for row in csv.DictReader(f):
                names[int(row["id"])] = (row["maker"], row["name"])
    except OSError:
        pass
    return names


CAR_NAMES = load_car_names()


class Lap:
    """Distance and time samples for one lap, for the live delta."""

    def __init__(self):
        self.distance = [0.0]
        self.time = [0.0]
        self.points = []  # track map points (x, z)
        self.fuel_start = None

    def add(self, distance, seconds, x, z):
        self.distance.append(distance)
        self.time.append(seconds)
        if not self.points or math.dist(self.points[-1], (x, z)) >= MAP_STEP_M:
            self.points.append((round(x, 1), round(z, 1)))

    def time_at(self, distance):
        """Time this lap needed to reach `distance` meters (linear interpolation)."""
        i = bisect.bisect_left(self.distance, distance)
        if i <= 0:
            return 0.0
        if i >= len(self.distance):
            return None
        d0, d1 = self.distance[i - 1], self.distance[i]
        t0, t1 = self.time[i - 1], self.time[i]
        return t0 + (t1 - t0) * (distance - d0) / (d1 - d0 or 1)


class Session:
    def __init__(self):
        self.reset()

    def reset(self):
        self.lap_no = None
        self.lap = Lap()
        self.frames = 0          # frames driven in the current lap
        self.distance = 0.0
        self.best_ref = None     # Lap object of the best lap, for the delta
        self.best_ref_ms = None
        self.laps = []           # [{"lap": n, "ms": time, "fuel": used}]
        self.last_game_ms = None
        self.top_speed = 0.0
        self.track = []          # map points of the reference lap
        self.track_version = 0
        self.fuel_per_lap = []
        self.last_packet_id = None

    def update(self, t, packet_type):
        """Feed one parsed packet. Returns the state for the dashboard."""
        new_lap = self.lap_no is not None and t["lap"] != self.lap_no
        if self.lap_no is not None and t["lap"] < self.lap_no:
            self.reset()  # race restarted
            new_lap = False
        if new_lap:
            self._finish_lap(t)
        self.lap_no = t["lap"]

        # Count game frames, so the clock also works in a replay and stops on pause
        step = 1
        if self.last_packet_id is not None:
            step = max(0, min(t["packet_id"] - self.last_packet_id, 30))
        self.last_packet_id = t["packet_id"]
        driving = t["on_track"] and not t["paused"] and not t["loading"]
        if driving and t["lap"] > 0:
            self.frames += step
            self.distance += t["speed_kmh"] / 3.6 * step / FPS
            x, _, z = t["position_xyz"]
            self.lap.add(self.distance, self.frames / FPS, x, z)
            if self.lap.fuel_start is None:
                self.lap.fuel_start = t["fuel_level"]
        self.top_speed = max(self.top_speed, t["speed_kmh"])

        # GT7's own lap time is exact: use it once it arrives
        if self.last_game_ms is None:
            self.last_game_ms = t["last_lap_ms"]
        elif t["last_lap_ms"] != self.last_game_ms and t["last_lap_ms"] > 0:
            self.last_game_ms = t["last_lap_ms"]
            if self.laps:
                self.laps[-1]["ms"] = t["last_lap_ms"]

        return self._state(t, packet_type)

    def _finish_lap(self, t):
        lap = self.lap
        ms = round(self.frames / FPS * 1000)
        fuel_used = None
        if lap.fuel_start is not None:
            fuel_used = round(lap.fuel_start - t["fuel_level"], 2)
        # Only complete laps count: skip the out lap (lap 0) and tiny laps
        if self.lap_no and self.lap_no > 0 and self.distance > 500:
            self.laps.append({"lap": self.lap_no, "ms": ms, "fuel": fuel_used})
            if fuel_used and fuel_used > 0:
                self.fuel_per_lap.append(fuel_used)
            if self.best_ref is None or ms < self.best_ref_ms:
                self.best_ref, self.best_ref_ms = lap, ms
                self.track = lap.points
                self.track_version += 1
        self.lap = Lap()
        self.frames = 0
        self.distance = 0.0

    def _state(self, t, packet_type):
        lap_s = self.frames / FPS
        delta = predicted = None
        if self.best_ref is not None and self.distance > 50:
            ref = self.best_ref.time_at(self.distance)
            if ref is not None:
                delta = lap_s - ref
                predicted = (self.best_ref_ms or 0) / 1000 + delta

        speed_ms = t["speed_kmh"] / 3.6
        slip = [None] * 4
        if speed_ms > 5:
            slip = [(-w * r) / speed_ms - 1 for w, r in zip(t["wheel_rps"], t["tyre_radius_m"])]
        braking = t["brake_pct"] > 5
        warnings = [
            ("lock" if s is not None and braking and s < -SLIP_WARNING else
             "spin" if s is not None and not braking and s > SLIP_WARNING else None)
            for s in slip
        ]

        maker, name = CAR_NAMES.get(t["car_id"], ("", f"Car #{t['car_id']}"))
        avg_fuel = sum(self.fuel_per_lap[-5:]) / len(self.fuel_per_lap[-5:]) if self.fuel_per_lap else None
        laps_left_total = t["total_laps"] - t["lap"] + 1 if t["total_laps"] > 0 else None
        fuel_laps = t["fuel_level"] / avg_fuel if avg_fuel else None
        best_ms = t["best_lap_ms"] if t["best_lap_ms"] > 0 else None
        last_ms = t["last_lap_ms"] if t["last_lap_ms"] > 0 else None

        return {
            "packet_type": packet_type,
            "car": {"id": t["car_id"], "maker": maker, "name": name},
            "on_track": t["on_track"], "paused": t["paused"], "loading": t["loading"],
            "speed": t["speed_kmh"], "rpm": t["rpm"],
            "rpm_alert": [t["rpm_alert_min"], t["rpm_alert_max"]],
            "gear": t["gear"], "suggested_gear": t["suggested_gear"],
            "in_gear": t["in_gear"],
            "throttle": t["throttle_pct"], "brake": t["brake_pct"],
            "throttle_f": t["throttle_filtered_pct"], "brake_f": t["brake_filtered_pct"],
            "rev_limiter": t["rev_limiter"], "tcs": t["tcs_active"], "asm": t["asm_active"],
            "has_turbo": t["has_turbo"], "boost": t["boost_bar"],
            "g": [t["g_lateral"], t["g_longitudinal"]] if t["g_lateral"] is not None else None,
            "steering": t["steering_deg"],
            "tyre_temp": t["tyre_temp_c"], "slip": slip, "slip_warning": warnings,
            "fuel": t["fuel_level"], "fuel_capacity": t["fuel_capacity"],
            "fuel_per_lap": avg_fuel, "fuel_laps": fuel_laps,
            "lap": t["lap"], "total_laps": t["total_laps"], "laps_left": laps_left_total,
            "lap_time": lap_s, "last_ms": last_ms, "best_ms": best_ms,
            "delta": delta, "predicted": predicted,
            "laps": self.laps[-12:],
            "top_speed": self.top_speed,
            "pos": [t["position_xyz"][0], t["position_xyz"][2]],
            "track_version": self.track_version,
            "distance": self.distance,
        }
