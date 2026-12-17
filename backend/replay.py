"""Plays back a recording made by live.py, with no PS5 needed.

Usage:
    python3 backend/replay.py recordings/gt7-20261216-210000.bin
    python3 backend/replay.py <file> --summary   # just print stats
"""
import argparse
import os
import sys
import time

sys.path.insert(0, os.path.dirname(__file__))
import gt7  # noqa: E402
from recording import read_packets  # noqa: E402


def main():
    ap = argparse.ArgumentParser(description="Replay a GT7 recording")
    ap.add_argument("file")
    ap.add_argument("--summary", action="store_true", help="print stats instead of playing")
    ap.add_argument("--speed", type=float, default=1.0, help="2 = twice as fast")
    args = ap.parse_args()

    count = bad = 0
    top_speed = max_rpm = 0.0
    types = set()
    t0 = time.time()
    for seconds, data in read_packets(args.file):
        ptype, plain = gt7.decrypt(data)
        if not plain:
            bad += 1
            continue
        count += 1
        types.add(ptype)
        t = gt7.parse(plain)
        top_speed = max(top_speed, t["speed_kmh"])
        max_rpm = max(max_rpm, t["rpm"])
        if not args.summary:
            wait = seconds / args.speed - (time.time() - t0)
            if wait > 0:
                time.sleep(wait)
            print(f"\r{t['speed_kmh']:6.1f} km/h | {t['rpm']:6.0f} rpm | "
                  f"gear {gt7.gear_label(t['gear']):>2} | thr {t['throttle_pct']:3.0f}% "
                  f"brk {t['brake_pct']:3.0f}%".ljust(80), end="", flush=True)
    print(f"\n{count} packets ({', '.join(sorted(types)) or 'none'}), {bad} unreadable, "
          f"top speed {top_speed:.1f} km/h, max {max_rpm:.0f} rpm")
    if count == 0:
        sys.exit(1)


if __name__ == "__main__":
    main()
