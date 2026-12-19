// Shared by every dashboard screen: connection, formatting, header, full screen.
// Each screen's own script defines onState(state), and optionally onTrack().

const $ = (id) => document.getElementById(id);
const css = (name) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();
const COLORS = {
  throttle: css("--throttle"), brake: css("--brake"), best: css("--best"),
  brand: css("--brand"), text: css("--text"), muted: css("--muted"), dim: css("--dim"), line: css("--line"),
};

let status = null;         // connection info
let track = [];            // map outline from the best lap: [[x, z, distance], ...]
let trackVersion = -1;

// ---------- formatting ----------
function fmtLap(ms) {
  if (ms == null || ms <= 0) return "-:--.---";
  const m = Math.floor(ms / 60000);
  const s = Math.floor(ms / 1000) % 60;
  return `${m}:${String(s).padStart(2, "0")}.${String(Math.floor(ms % 1000)).padStart(3, "0")}`;
}
function fmtDelta(s) {
  if (s == null) return "-.---";
  return (s < 0 ? "−" : "+") + Math.abs(s).toFixed(3);
}
function gearLabel(g) { return g === 0 ? "R" : g === 15 ? "N" : String(g); }

function setText(id, v) { const el = $(id); if (el.textContent !== v) el.textContent = v; }


function tyreColor(c) {
  // cold blue -> working green -> hot amber -> too hot red
  const stops = [[40, [77, 163, 255]], [65, [47, 213, 138]], [95, [47, 213, 138]], [110, [255, 176, 32]], [125, [255, 79, 90]]];
  if (c <= stops[0][0]) return stops[0][1];
  for (let i = 1; i < stops.length; i++) {
    if (c <= stops[i][0]) {
      const [a, ca] = stops[i - 1], [b, cb] = stops[i];
      const k = (c - a) / (b - a);
      return ca.map((v, j) => Math.round(v + (cb[j] - v) * k));
    }
  }
  return stops[stops.length - 1][1];
}

function prepCanvas(cv) {
  const dpr = window.devicePixelRatio || 1;
  const w = cv.clientWidth, h = cv.clientHeight;
  if (cv.width !== Math.round(w * dpr) || cv.height !== Math.round(h * dpr)) {
    cv.width = Math.round(w * dpr); cv.height = Math.round(h * dpr);
  }
  const ctx = cv.getContext("2d");
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, w, h);
  return [ctx, w, h];
}

// ---------- data in ----------
function connect(onState) {
  const es = new EventSource("/stream");
  es.onmessage = (e) => {
    const s = JSON.parse(e.data);
    if (s.track_version !== trackVersion) loadTrack(s.track_version);
    showCar(s.car);
    onState(s);
  };
  es.addEventListener("status", (e) => { status = JSON.parse(e.data); renderStatus(); });
  es.onerror = () => { status = { connected: false, server_down: true }; renderStatus(); };
}

async function loadTrack(version) {
  trackVersion = version;
  try {
    const r = await fetch("/track");
    const data = await r.json();
    track = data.points;
    trackVersion = data.version;
  } catch (e) { trackVersion = -1; }
}

let shownCar = null;
function showCar(car) {
  if (shownCar === car.id) return;
  shownCar = car.id;
  setText("car-maker", car.maker);
  setText("car-name", car.name);
}

// Fits track points into a canvas. Returns a function from [x, z] to pixels.
function fitTrack(points, w, h, pad) {
  let minX = Infinity, maxX = -Infinity, minZ = Infinity, maxZ = -Infinity;
  for (const p of points) { minX = Math.min(minX, p[0]); maxX = Math.max(maxX, p[0]); minZ = Math.min(minZ, p[1]); maxZ = Math.max(maxZ, p[1]); }
  const scale = Math.min((w - pad * 2) / (maxX - minX || 1), (h - pad * 2) / (maxZ - minZ || 1));
  const ox = (w - (maxX - minX) * scale) / 2, oz = (h - (maxZ - minZ) * scale) / 2;
  // GT7: x grows to the east, z grows to the south, so z can be drawn straight down
  return (p) => [ox + (p[0] - minX) * scale, oz + (p[1] - minZ) * scale];
}

// ---------- header ----------
function renderStatus() {
  const el = $("status");
  el.className = "status";
  let text = "Connecting";
  if (status && status.server_down) { el.classList.add("lost"); text = "Dashboard server stopped"; }
  else if (status && status.connected) {
    el.classList.add(status.source === "replay" ? "replay" : "live");
    text = `${status.source === "replay" ? "Replay" : "Live"} · ${status.rate} Hz`;
  } else if (status) { el.classList.add("lost"); text = status.message || "No data"; }
  $("status-text").textContent = text;

  const overlay = $("overlay");
  const waiting = !status || !status.connected;
  overlay.classList.toggle("hidden", !waiting);
  if (waiting) {
    $("overlay-text").textContent = status && status.server_down
      ? "The dashboard server is not running. Open Manzanitos Racing again (or run: cargo run -p manzanitos)."
      : (status && status.message) || "Connecting to the dashboard ...";
  }
}

// Full screen with the button or the F key. While the page is open the
// laptop screen stays awake, so it does not dim in the middle of a race.
function toggleFullscreen() {
  if (document.fullscreenElement) document.exitFullscreen();
  else document.documentElement.requestFullscreen().catch(() => {});
}
$("fullscreen").addEventListener("click", toggleFullscreen);
document.addEventListener("keydown", (e) => { if (e.key === "f" || e.key === "F") toggleFullscreen(); });

let wakeLock = null;
async function keepAwake() {
  try { if ("wakeLock" in navigator && !wakeLock) wakeLock = await navigator.wakeLock.request("screen"); }
  catch (e) { /* not allowed right now, try again later */ }
  if (wakeLock) wakeLock.addEventListener("release", () => { wakeLock = null; });
}
document.addEventListener("visibilitychange", () => { if (document.visibilityState === "visible") keepAwake(); });
document.addEventListener("click", keepAwake);
keepAwake();

