"""Runs the dashboard: reads GT7 data and shows it in your web browser.

Usage (from the project folder):
    python3 backend/server.py                      # live from the PS5
    python3 backend/server.py --ps5 192.168.0.104  # if it cannot find the PS5
    python3 backend/server.py --replay tests/recordings/sample-laps.bin

Then open http://localhost:8000 (it opens by itself). A phone or tablet on the
same Wi-Fi can open the other address it prints. Ctrl+C to stop.
"""
import argparse
import json
import os
import signal
import socket
import sys
import threading
import time
import webbrowser
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer

sys.path.insert(0, os.path.dirname(__file__))
import gt7  # noqa: E402
import live  # noqa: E402
from recording import Recorder, read_packets  # noqa: E402
from session import Session  # noqa: E402

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
DASHBOARD = os.path.join(ROOT, "dashboard")
SEND_EVERY = 1 / 30  # the page gets 30 updates a second, plenty for the eye


class Hub:
    """Holds the latest state. The data thread writes, the web pages read."""

    def __init__(self, source):
        self.session = Session()
        self.source = source
        self.lock = threading.Lock()
        self.state = None
        self.seq = 0
        self.packet_times = []
        self.last_packet = 0.0
        self.message = "Starting ..."
        self.recorder = None

    def packet(self, data):
        ptype, plain = gt7.decrypt(data)
        if not plain:
            return
        state = self.session.update(gt7.parse(plain), ptype)
        now = time.time()
        with self.lock:
            self.packet_times = [t for t in self.packet_times if now - t < 1] + [now]
            self.last_packet = now
            self.state = state
            self.seq += 1

    def snapshot(self):
        with self.lock:
            connected = time.time() - self.last_packet < 2
            status = {"source": self.source, "connected": connected,
                      "rate": len(self.packet_times) if connected else 0,
                      "message": self.message}
            return self.seq, self.state, status

    def track(self):
        with self.lock:
            return {"version": self.session.track_version, "points": self.session.track}


def run_live(hub, ps5, ptype, record):
    sock = live.open_socket()
    while not ps5:
        hub.message = "Looking for the PS5 ..."
        ps5 = live.find_ps5(sock, ptype) or live.find_ps5(sock, "A")
        if not ps5:
            hub.message = "No answer from GT7. Is the PS5 on with GT7 open?"
            time.sleep(2)
    hub.message = f"PS5 at {ps5}"
    print(f"Connected to PS5 at {ps5}")
    recorder = None
    if record:
        folder = os.path.join(ROOT, "recordings")
        os.makedirs(folder, exist_ok=True)
        recorder = Recorder(os.path.join(folder, time.strftime("gt7-%Y%m%d-%H%M%S.bin")))
        hub.recorder = recorder
        print(f"Recording to {os.path.relpath(recorder.file.name)}")
    sock.settimeout(0.5)
    start = time.time()
    last_heartbeat = 0.0
    while True:
        if time.time() - last_heartbeat >= live.HEARTBEAT_EVERY:
            sock.sendto(ptype.encode(), (ps5, gt7.SEND_PORT))
            last_heartbeat = time.time()
        try:
            data, (ip, _) = sock.recvfrom(4096)
        except socket.timeout:
            continue
        if ip != ps5:
            continue
        if recorder:
            with hub.lock:
                if not recorder.file.closed:
                    recorder.add(time.time() - start, data)
        hub.packet(data)


def run_replay(hub, path, speed):
    packets = list(read_packets(path))
    if not packets:
        sys.exit(f"{path} has no packets")
    hub.message = f"Replay of {os.path.basename(path)}"
    while True:
        hub.session.reset()
        t0 = time.time()
        for seconds, data in packets:
            wait = seconds / speed - (time.time() - t0)
            if wait > 0:
                time.sleep(wait)
            hub.packet(data)


def make_handler(hub):
    class Handler(SimpleHTTPRequestHandler):
        def __init__(self, *args, **kwargs):
            super().__init__(*args, directory=DASHBOARD, **kwargs)

        def log_message(self, *args):
            pass  # keep the terminal quiet

        def do_GET(self):
            if self.path == "/stream":
                return self.stream()
            if self.path == "/track":
                return self.send_json(hub.track())
            return super().do_GET()

        def send_json(self, obj):
            body = json.dumps(obj).encode()
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def stream(self):
            """Server-Sent Events: one long response the page reads line by line."""
            self.send_response(200)
            self.send_header("Content-Type", "text/event-stream")
            self.send_header("Cache-Control", "no-cache")
            self.end_headers()
            last_seq = -1
            last_status = 0.0
            try:
                while True:
                    seq, state, status = hub.snapshot()
                    out = b""
                    if seq != last_seq and state:
                        out += b"data: " + json.dumps(state).encode() + b"\n\n"
                        last_seq = seq
                    if time.time() - last_status > 0.5:
                        out += b"event: status\ndata: " + json.dumps(status).encode() + b"\n\n"
                        last_status = time.time()
                    if out:
                        self.wfile.write(out)
                        self.wfile.flush()
                    time.sleep(SEND_EVERY)
            except (BrokenPipeError, ConnectionResetError):
                pass  # the page was closed

    return Handler


def main():
    ap = argparse.ArgumentParser(description="Manzanitos Racing dashboard")
    ap.add_argument("--ps5", help="PS5 IP address (found by itself if left out)")
    ap.add_argument("--type", default="~", choices=list(gt7.PACKET_TYPES))
    ap.add_argument("--replay", metavar="FILE", help="play a recording instead of the PS5")
    ap.add_argument("--speed", type=float, default=1.0, help="replay speed, 2 = twice as fast")
    ap.add_argument("--port", type=int, default=8000)
    ap.add_argument("--no-record", action="store_true", help="do not save a recording")
    ap.add_argument("--no-browser", action="store_true", help="do not open the browser")
    args = ap.parse_args()

    # Stopping from outside (not Ctrl+C) still saves the recording properly
    signal.signal(signal.SIGTERM, lambda *_: (_ for _ in ()).throw(KeyboardInterrupt()))

    hub = Hub("replay" if args.replay else "live")
    if args.replay:
        worker = threading.Thread(target=run_replay, args=(hub, args.replay, args.speed), daemon=True)
    else:
        worker = threading.Thread(target=run_live, args=(hub, args.ps5, args.type, not args.no_record),
                                  daemon=True)
    worker.start()

    try:
        server = ThreadingHTTPServer(("0.0.0.0", args.port), make_handler(hub))
    except OSError:
        sys.exit(f"Port {args.port} is busy. Is the dashboard already running? Or use --port 8001")
    server.daemon_threads = True
    url = f"http://localhost:{args.port}"
    print(f"Dashboard: {url}")
    try:
        print(f"On a phone or tablet (same Wi-Fi): http://{live.my_local_ip()}:{args.port}")
    except OSError:
        pass
    print("Ctrl+C to stop.")
    if not args.no_browser:
        threading.Timer(0.5, webbrowser.open, args=(url,)).start()
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        print("\nStopped.")
    if hub.recorder:
        with hub.lock:
            hub.recorder.close()
        print(f"Saved {hub.recorder.count} packets to {os.path.relpath(hub.recorder.file.name)}")


if __name__ == "__main__":
    main()
