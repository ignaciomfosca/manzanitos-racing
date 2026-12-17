"""Connects to GT7 on your PS5 and prints live telemetry.

Usage (from the project folder):
    python3 backend/live.py                  # finds the PS5 by itself
    python3 backend/live.py --ps5 192.168.0.50
    python3 backend/live.py --no-record      # do not save a recording

Press Ctrl+C to stop. A recording is saved in the recordings/ folder.
"""
import argparse
import ipaddress
import os
import socket
import sys
import time

sys.path.insert(0, os.path.dirname(__file__))
import gt7  # noqa: E402
from recording import Recorder  # noqa: E402

HEARTBEAT_EVERY = 1.0  # seconds. GT7 stops sending if it stops hearing from us.


def open_socket():
    sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    sock.setsockopt(socket.SOL_SOCKET, socket.SO_BROADCAST, 1)
    try:
        sock.bind(("0.0.0.0", gt7.RECEIVE_PORT))
    except OSError:
        sys.exit(f"Port {gt7.RECEIVE_PORT} is busy. Is another copy of this script running?")
    return sock


def my_local_ip():
    probe = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    try:
        probe.connect(("8.8.8.8", 80))  # sends nothing, just picks the network card
        return probe.getsockname()[0]
    finally:
        probe.close()


def find_ps5(sock, ptype, seconds=5):
    """Shouts hello to the whole home network and waits for GT7 to answer."""
    net = ipaddress.ip_network(my_local_ip() + "/24", strict=False)
    print(f"Looking for the PS5 on {net} ...")
    hello = ptype.encode()
    targets = [str(net.broadcast_address), "255.255.255.255"]
    deadline = time.time() + seconds
    sock.settimeout(0.5)
    sweeps = 0
    while time.time() < deadline:
        for target in targets:
            try:
                sock.sendto(hello, (target, gt7.SEND_PORT))
            except OSError:
                pass
        # Some routers block broadcasts, so halfway through also knock on every door.
        if sweeps == 0 and time.time() > deadline - seconds / 2:
            targets += [str(h) for h in net.hosts()]
            sweeps = 1
        try:
            data, (ip, _) = sock.recvfrom(4096)
        except socket.timeout:
            continue
        if gt7.decrypt(data)[0]:
            return ip
    return None


def main():
    ap = argparse.ArgumentParser(description="Live GT7 telemetry")
    ap.add_argument("--ps5", help="PS5 IP address (Settings > Network > Connection Status)")
    ap.add_argument("--type", default="~", choices=list(gt7.PACKET_TYPES),
                    help='packet type to ask for: "~" has the most data, "A" is the oldest')
    ap.add_argument("--no-record", action="store_true", help="do not save a recording")
    args = ap.parse_args()

    sock = open_socket()
    ps5 = args.ps5 or find_ps5(sock, args.type) or find_ps5(sock, "A")
    if not ps5:
        sys.exit("No answer from GT7. Check that the PS5 is on, GT7 is open, "
                 "and both are on the same network. Or pass --ps5 <ip>.")

    recorder = None
    if not args.no_record:
        folder = os.path.join(os.path.dirname(__file__), "..", "recordings")
        os.makedirs(folder, exist_ok=True)
        path = os.path.join(folder, time.strftime("gt7-%Y%m%d-%H%M%S.bin"))
        recorder = Recorder(path)

    ptype = args.type
    print(f"Connected to PS5 at {ps5}, asking for packet type '{ptype}'. Ctrl+C to stop.\n")
    sock.settimeout(0.5)
    start = time.time()
    last_heartbeat = 0
    last_packet = time.time()
    received = 0
    try:
        while True:
            now = time.time()
            if now - last_heartbeat >= HEARTBEAT_EVERY:
                sock.sendto(ptype.encode(), (ps5, gt7.SEND_PORT))
                last_heartbeat = now
            try:
                data, (ip, _) = sock.recvfrom(4096)
            except socket.timeout:
                if time.time() - last_packet > 3:
                    if ptype != "A" and received == 0:
                        ptype = "A"  # older GT7 versions only know "A"
                        print("No answer to '~', falling back to 'A' ...")
                    else:
                        print("\rWaiting for data (is GT7 open?) ...".ljust(100), end="", flush=True)
                    last_packet = time.time()
                continue
            if ip != ps5:
                continue
            got_type, plain = gt7.decrypt(data)
            if not plain:
                continue
            received += 1
            last_packet = time.time()
            if recorder:
                recorder.add(last_packet - start, data)
            t = gt7.parse(plain)
            line = (f"{t['speed_kmh']:6.1f} km/h | {t['rpm']:6.0f} rpm | "
                    f"gear {gt7.gear_label(t['gear']):>2} | "
                    f"thr {t['throttle_pct']:3.0f}% brk {t['brake_pct']:3.0f}% | "
                    f"lap {t['lap']}/{t['total_laps']} last {gt7.format_lap(t['last_lap_ms'])} | "
                    f"[{got_type}] #{received}")
            if t["paused"]:
                line += " (paused)"
            print("\r" + line.ljust(100), end="", flush=True)
    except KeyboardInterrupt:
        pass
    finally:
        print()
        if recorder:
            recorder.close()
            print(f"Saved {recorder.count} packets to {os.path.relpath(recorder.file.name)}")


if __name__ == "__main__":
    main()
