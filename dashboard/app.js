// Manzanitos Racing dashboard.
// The Python server sends the car's state about 30 times a second (/stream).
// We keep the newest one and draw it on every screen refresh.

const $ = (id) => document.getElementById(id);
const css = (name) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();
const COLORS = {
  throttle: css("--throttle"), brake: css("--brake"), best: css("--best"),
  brand: css("--brand"), text: css("--text"), muted: css("--muted"), dim: css("--dim"), line: css("--line"),
};

let state = null;          // newest car state
let status = null;         // connection info
let track = [];            // map outline from the best lap: [[x, z], ...]
let trackVersion = -1;
let trail = [];            // where the car went this lap
let trailLap = null;
const trace = [];          // pedals over time: {t, thr, brk}
const gTrail = [];         // last G-force points
const TRACE_SECONDS = 10;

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

// ---------- data in ----------
function connect() {
  const es = new EventSource("/stream");
  es.onmessage = (e) => onState(JSON.parse(e.data));
  es.addEventListener("status", (e) => { status = JSON.parse(e.data); renderStatus(); });
  es.onerror = () => { status = { connected: false, server_down: true }; renderStatus(); };
}

function onState(s) {
  const now = performance.now() / 1000;
  if (state && s.lap < state.lap) { trail = []; track = []; trackVersion = -1; } // restarted
  state = s;
  if (s.track_version !== trackVersion) loadTrack(s.track_version);
  if (trailLap !== s.lap) { trail = []; trailLap = s.lap; }
  if (s.on_track && !s.paused) {
    const last = trail[trail.length - 1];
    if (!last || Math.hypot(last[0] - s.pos[0], last[1] - s.pos[1]) > 3) trail.push(s.pos);
  }
  trace.push({ t: now, thr: s.throttle, brk: s.brake });
  while (trace.length && now - trace[0].t > TRACE_SECONDS) trace.shift();
  if (s.g) { gTrail.push(s.g); if (gTrail.length > 45) gTrail.shift(); }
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
      ? "The dashboard server is not running. Start it with: python3 backend/server.py"
      : (status && status.message) || "Connecting to the dashboard ...";
  }
}

// ---------- shift lights ----------
const shiftEl = $("shift");
const LIGHTS = 15;
for (let i = 0; i < LIGHTS; i++) {
  const d = document.createElement("i");
  d.className = i < 5 ? "g" : i < 10 ? "a" : "r";
  shiftEl.appendChild(d);
}
function renderShift(s) {
  const [lo, hi] = s.rpm_alert;
  const start = lo * 0.82;
  const frac = hi > start ? (s.rpm - start) / (hi - start) : 0;
  const lit = Math.max(0, Math.min(LIGHTS, Math.round(frac * LIGHTS)));
  shiftEl.classList.toggle("flash", s.rpm >= hi || s.rev_limiter);
  [...shiftEl.children].forEach((d, i) => d.classList.toggle("on", i < lit));
}

// ---------- panels ----------
function setText(id, v) { const el = $(id); if (el.textContent !== v) el.textContent = v; }

function renderTiming(s) {
  setText("lap-no", s.total_laps > 0 ? `${s.lap} / ${s.total_laps}` : String(Math.max(s.lap, 0)));
  setText("lap-time", fmtLap(s.lap_time * 1000));

  const d = $("delta");
  setText("delta", fmtDelta(s.delta));
  d.className = "delta-value num" + (s.delta == null ? "" : s.delta < 0 ? " faster" : " slower");
  const fill = $("delta-fill");
  if (s.delta == null) { fill.style.width = "0"; }
  else {
    const w = Math.min(Math.abs(s.delta) / 2, 1) * 50; // full bar = 2 seconds
    fill.style.width = w + "%";
    fill.style.left = s.delta < 0 ? (50 - w) + "%" : "50%";
    fill.style.background = s.delta < 0 ? COLORS.throttle : COLORS.brake;
  }

  setText("last", fmtLap(s.last_ms));
  setText("best", fmtLap(s.best_ms));
  setText("predicted", fmtLap(s.predicted != null ? s.predicted * 1000 : null));
  const ld = $("last-diff");
  if (s.last_ms && s.best_ms && s.last_ms !== s.best_ms) {
    const diff = (s.last_ms - s.best_ms) / 1000;
    ld.textContent = fmtDelta(diff); ld.className = "sub num " + (diff < 0 ? "faster" : "slower");
  } else { ld.textContent = s.last_ms && s.last_ms === s.best_ms ? "best lap" : ""; ld.className = "sub"; }

  const laps = s.laps.slice().reverse();
  const html = laps.map((l) => {
    const best = s.best_ms && l.ms === s.best_ms;
    const diff = s.best_ms && !best ? fmtDelta((l.ms - s.best_ms) / 1000) : best ? "best" : "";
    return `<li class="${best ? "best" : ""}"><span class="n">L${l.lap}</span><span class="t num">${fmtLap(l.ms)}</span><span class="d num">${diff}</span></li>`;
  }).join("");
  const list = $("laps");
  if (list.dataset.html !== html) { list.innerHTML = html; list.dataset.html = html; }
}

function renderDrive(s) {
  setText("gear", gearLabel(s.gear));
  const sg = s.suggested_gear;
  const sug = $("suggest");
  const show = sg !== 15 && sg !== s.gear && s.gear !== 0 && s.gear !== 15;
  sug.classList.toggle("show", show);
  if (show) setText("suggest", (sg > s.gear ? "↑ " : "↓ ") + sg);

  setText("speed", String(Math.round(s.speed)));
  setText("rpm", Math.round(s.rpm).toLocaleString("en-US"));
  const max = s.rpm_alert[1] * 1.08 || 9000;
  $("rpm-fill").style.width = Math.min(100, (s.rpm / max) * 100) + "%";
  $("rpm-fill").classList.toggle("hot", s.rpm >= s.rpm_alert[0]);
  $("rpm-red").style.width = Math.max(0, 100 - (s.rpm_alert[0] / max) * 100) + "%";

  $("tcs").classList.toggle("on", s.tcs);
  $("asm").classList.toggle("on", s.asm);
  $("limiter").classList.toggle("on", s.rev_limiter);
  $("boost-pill").hidden = !s.has_turbo;
  if (s.has_turbo) setText("boost", s.boost.toFixed(2));
}

function renderPedals(s) {
  $("thr-bar").style.height = s.throttle + "%";
  $("brk-bar").style.height = s.brake + "%";
  setText("thr", String(Math.round(s.throttle)));
  setText("brk", String(Math.round(s.brake)));
}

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

function renderTyres(s) {
  s.tyre_temp.forEach((c, i) => {
    const el = $(`tyre-${i}`);
    const [r, g, b] = tyreColor(c);
    el.style.background = `rgba(${r},${g},${b},0.22)`;
    el.querySelector(".ttemp").textContent = Math.round(c);
    el.querySelector(".ttemp").style.color = `rgb(${r},${g},${b})`;
    const w = s.slip_warning[i];
    el.classList.toggle("lock", w === "lock");
    el.classList.toggle("spin", w === "spin");
    el.querySelector(".twarn").textContent = w === "lock" ? "LOCK" : w === "spin" ? "SPIN" : "";
    el.querySelector(".twarn").style.color = w === "lock" ? COLORS.brake : css("--amber");
  });
}

function renderInfo(s) {
  setText("fuel", s.fuel_capacity > 0 ? `${s.fuel.toFixed(1)} L` : "-");
  let sub = "";
  if (s.fuel_capacity <= 0) sub = "no fuel data";
  else if (s.fuel_laps != null) sub = `${s.fuel_laps.toFixed(1)} laps left · ${s.fuel_per_lap.toFixed(2)} L/lap`;
  else if (s.laps.length && s.fuel >= s.fuel_capacity) sub = "fuel use is off";
  else sub = "laps left after 1 lap";
  setText("fuel-sub", sub);
  setText("top", String(Math.round(s.top_speed)));
}

// ---------- canvases ----------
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

function drawMap(s) {
  const [ctx, w, h] = prepCanvas($("map"));
  const outline = track.length > 10 ? track : trail;
  $("map-hint").textContent = track.length > 10 ? "from your best lap" : "map appears after one full lap";
  if (outline.length < 2) return;
  let minX = Infinity, maxX = -Infinity, minZ = Infinity, maxZ = -Infinity;
  for (const [x, z] of outline) { minX = Math.min(minX, x); maxX = Math.max(maxX, x); minZ = Math.min(minZ, z); maxZ = Math.max(maxZ, z); }
  const pad = 14;
  const scale = Math.min((w - pad * 2) / (maxX - minX || 1), (h - pad * 2) / (maxZ - minZ || 1));
  const ox = (w - (maxX - minX) * scale) / 2, oz = (h - (maxZ - minZ) * scale) / 2;
  // GT7: x grows to the east, z grows to the south, so z can be drawn straight down
  const P = ([x, z]) => [ox + (x - minX) * scale, oz + (z - minZ) * scale];

  const line = (pts, color, width, close) => {
    ctx.beginPath();
    pts.forEach((p, i) => { const [a, b] = P(p); i ? ctx.lineTo(a, b) : ctx.moveTo(a, b); });
    if (close) ctx.closePath();
    ctx.strokeStyle = color; ctx.lineWidth = width; ctx.lineJoin = "round"; ctx.lineCap = "round"; ctx.stroke();
  };
  if (track.length > 10) line(track, "#2a2f37", 7, true);
  if (trail.length > 1) line(trail, "rgba(242,243,245,0.55)", 2, false);

  const [cx, cz] = P(s.pos);
  ctx.beginPath(); ctx.arc(cx, cz, 9, 0, Math.PI * 2); ctx.fillStyle = "rgba(232,66,59,0.25)"; ctx.fill();
  ctx.beginPath(); ctx.arc(cx, cz, 5, 0, Math.PI * 2); ctx.fillStyle = COLORS.brand; ctx.fill();
}

function drawTrace() {
  const [ctx, w, h] = prepCanvas($("trace"));
  ctx.strokeStyle = COLORS.line; ctx.lineWidth = 1;
  [0.25, 0.5, 0.75].forEach((f) => { ctx.beginPath(); ctx.moveTo(0, h * f); ctx.lineTo(w, h * f); ctx.stroke(); });
  if (trace.length < 2) return;
  const now = trace[trace.length - 1].t;
  const X = (t) => w - ((now - t) / TRACE_SECONDS) * w;
  const Y = (v) => h - 2 - (v / 100) * (h - 4);
  const series = (key, color) => {
    ctx.beginPath();
    trace.forEach((p, i) => (i ? ctx.lineTo(X(p.t), Y(p[key])) : ctx.moveTo(X(p.t), Y(p[key]))));
    ctx.strokeStyle = color; ctx.lineWidth = 2; ctx.stroke();
    ctx.lineTo(X(now), h); ctx.lineTo(X(trace[0].t), h); ctx.closePath();
    ctx.fillStyle = color + "22"; ctx.fill();
  };
  series("thr", COLORS.throttle);
  series("brk", COLORS.brake);
}

function drawG(s) {
  const [ctx, w, h] = prepCanvas($("gcircle"));
  const r = Math.min(w, h) / 2 - 6, cx = w / 2, cy = h / 2;
  const MAXG = 3;
  ctx.strokeStyle = COLORS.line; ctx.lineWidth = 1;
  for (let g = 1; g <= MAXG; g++) { ctx.beginPath(); ctx.arc(cx, cy, (r * g) / MAXG, 0, Math.PI * 2); ctx.stroke(); }
  ctx.beginPath(); ctx.moveTo(cx - r, cy); ctx.lineTo(cx + r, cy); ctx.moveTo(cx, cy - r); ctx.lineTo(cx, cy + r); ctx.stroke();
  ctx.fillStyle = COLORS.dim; ctx.font = "10px -apple-system, sans-serif";
  ctx.fillText("1G", cx + 3, cy - r / MAXG - 3); ctx.fillText("2G", cx + 3, cy - (2 * r) / MAXG - 3);
  if (!s.g) { setText("g-text", "needs packet type B"); return; }
  // Lateral to the side, braking pushes the dot up (like your body going forward)
  const pt = ([lat, lon]) => [cx + (lat / MAXG) * r, cy + (lon / MAXG) * r];
  gTrail.forEach((g, i) => {
    const [x, y] = pt(g);
    ctx.beginPath(); ctx.arc(x, y, 2, 0, Math.PI * 2);
    ctx.fillStyle = `rgba(242,243,245,${(i / gTrail.length) * 0.35})`; ctx.fill();
  });
  const [x, y] = pt(s.g);
  ctx.beginPath(); ctx.arc(x, y, 6, 0, Math.PI * 2); ctx.fillStyle = COLORS.brand; ctx.fill();
  const total = Math.hypot(s.g[0], s.g[1]);
  setText("g-text", `${total.toFixed(1)} G`);
}

// ---------- main loop ----------
let lastCar = null;
function frame() {
  const s = state;
  if (s) {
    if (lastCar !== s.car.id) {
      lastCar = s.car.id;
      setText("car-maker", s.car.maker);
      setText("car-name", s.car.name);
    }
    renderShift(s); renderTiming(s); renderDrive(s); renderPedals(s); renderTyres(s); renderInfo(s);
    drawMap(s); drawTrace(); drawG(s);
  }
  requestAnimationFrame(frame);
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

connect();
requestAnimationFrame(frame);
