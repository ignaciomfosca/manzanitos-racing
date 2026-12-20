// Shared by every dashboard screen: connection, formatting, header, full screen.
// Each screen's own script defines onState(state), and optionally onTrack().

const $ = (id) => document.getElementById(id);
const css = (name) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();
const COLORS = {
  throttle: css("--throttle"), brake: css("--brake"), best: css("--best"),
  brand: css("--brand"), text: css("--text"), muted: css("--muted"), dim: css("--dim"), line: css("--line"),
};

let status = null;         // connection info
let lastState = null;      // newest car state, for the session summary
let lastPacketAt = 0;      // when it arrived (ms)
let track = [];            // map outline from the best lap: [[x, z, distance], ...]
let trackVersion = -1;

// ---------- corners this session ----------
// Every corner you drove this session, compared with your best lap:
// {lap, n, c} where c is what the server sends as engineer.corner.
// The Coach and Engineer screens use it for "where do I lose time".
let records = [];
let lastCornerKey = "";
let lastLapSeen = null;
function trackCorners(s) {
  if (lastLapSeen != null && s.lap < lastLapSeen) { records = []; lastCornerKey = ""; } // restarted
  lastLapSeen = s.lap;
  const c = s.engineer.corner;
  if (!c || c.time_delta == null) return;
  const key = `${s.lap}:${c.n}:${c.time_delta}`;
  if (key === lastCornerKey) return;
  lastCornerKey = key;
  records = records.filter((r) => !(r.lap === s.lap && r.n === c.n));
  records.push({ lap: s.lap, n: c.n, c });
}

// Green when you gained time, red when you lost it. 0.15 s = full color.
function chipColor(dt) {
  if (Math.abs(dt) < 0.02) return "rgba(125,133,144,0.25)";
  const k = 0.25 + 0.45 * Math.min(Math.abs(dt) / 0.15, 1);
  return dt < 0 ? `rgba(47,213,138,${k})` : `rgba(255,79,90,${k})`;
}

// One colored box per corner, with this lap's time against your best lap.
function cornerChips(s, count, nextN) {
  if (!count) return '<span class="muted">Corners show up after your first full lap.</span>';
  const now = new Map(records.filter((r) => r.lap === s.lap).map((r) => [r.n, r.c.time_delta]));
  return Array.from({ length: count }, (_, i) => {
    const k = i + 1;
    const dt = now.get(k);
    const style = dt == null ? "" : ` style="background:${chipColor(dt)}"`;
    const txt = dt == null ? "" : (dt > 0 ? "+" : dt < 0 ? "−" : "") + Math.abs(dt).toFixed(2);
    return `<div class="chip${nextN === k ? " next" : ""}"${style}><b>${k}</b><span class="num">${txt}</span></div>`;
  }).join("");
}

function setHtml(id, html) { const el = $(id); if (el.dataset.html !== html) { el.innerHTML = html; el.dataset.html = html; } }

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
  // Sharper than before so a glance tells cold, good and hot apart.
  // GT7 does not say which tyre compound is fitted, so this window fits all.
  const stops = [[55, [77, 163, 255]], [65, [47, 213, 138]], [95, [47, 213, 138]], [102, [255, 176, 32]], [110, [255, 79, 90]]];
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
    lastState = s; lastPacketAt = Date.now();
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
// Every screen shares the same top bar, built here so the three pages stay alike.
const SCREENS = [
  ["/", "Driver"],
  ["/coach.html", "Coach"],
  ["/companion.html", "Companion"],
  ["/engineer.html", "Engineer"],
];
function buildHeader() {
  const here = location.pathname === "/index.html" ? "/" : location.pathname;
  const tabs = SCREENS.map(([href, name]) =>
    `<a href="${href}"${href === here ? ' class="active"' : ""}>${name}</a>`).join("");
  $("top").innerHTML = `
  <div class="left">
    <div class="brand"><span class="brand-mark"></span><span class="brand-name">Manzanitos Racing</span></div>
    <nav class="tabs">${tabs}</nav>
  </div>
  <div class="car"><span id="car-maker"></span> <strong id="car-name">Waiting for car</strong></div>
  <div class="right">
    <span class="driver-name" id="driver-name"></span>
    <div class="status" id="status"><span class="dot"></span><span id="status-text">Connecting</span></div>
    <button class="fs" id="end-btn" title="See the summary of this session">End session</button>
    <button class="fs" id="about-btn" title="About and settings">About</button>
    <button class="fs" id="fullscreen" title="Full screen (F)">Full screen</button>
  </div>`;
}
buildHeader();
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



// ---------- about and settings ----------
// No accounts: the app runs on your own computer and only talks to your PS5,
// so there is nobody to log in to. The driver name is kept in this browser only.
const REPO_URL = "https://github.com/ignaciomfosca/manzanitos-racing";
const NAME_KEY = "manzanitos.driverName";

function driverName() { try { return localStorage.getItem(NAME_KEY) || ""; } catch (e) { return ""; } }
function showDriverName() { setText("driver-name", driverName()); }

function buildAbout() {
  const box = document.createElement("div");
  box.className = "modal hidden";
  box.id = "about";
  box.innerHTML = `
  <div class="modal-box" role="dialog" aria-labelledby="about-title">
    <button class="modal-close" id="about-close" title="Close (Esc)">×</button>
    <div class="about-head">
      <span class="brand-mark big"></span>
      <div>
        <h2 id="about-title">Manzanitos Racing</h2>
        <span class="sub">Version <b id="about-version">-</b></span>
      </div>
    </div>
    <p>A free, open-source telemetry dashboard for Gran Turismo 7 on PS5. It reads the numbers the game sends over your Wi-Fi and shows what the game itself does not: your lap delta, which corners cost you time, tyre and fuel trends.</p>
    <div class="about-screens">
      <div><b>Driver</b><span>Gear, speed, delta and the basics, for a screen next to the TV.</span></div>
      <div><b>Coach</b><span>Big and simple, for a quick look on a straight: which corner is next and where you lose time.</span></div>
      <div><b>Companion</b><span>Straight answers for long races: fuel to the finish, which lap to pit, laps to go, pace and tyres.</span></div>
      <div><b>Engineer</b><span>Everything in detail, for a friend watching you drive.</span></div>
    </div>
    <label class="field">
      <span class="label">Your driver name</span>
      <input id="name-input" maxlength="24" placeholder="For example: Memph" autocomplete="off">
      <span class="sub">Saved on this device only. There are no accounts: everything runs on your own computer and network.</span>
    </label>
    <div class="about-links">
      <a href="${REPO_URL}" target="_blank" rel="noopener">Source code on GitHub</a>
      <span>MIT license</span>
      <span>Made by Memph for La Pandilla Manzanita</span>
    </div>
    <p class="fine">Not made by or connected to Sony Interactive Entertainment or Polyphony Digital. Gran Turismo is their trademark.</p>
  </div>`;
  document.body.appendChild(box);

  const input = $("name-input");
  input.value = driverName();
  input.addEventListener("input", () => {
    try { localStorage.setItem(NAME_KEY, input.value.trim()); } catch (e) { /* private mode */ }
    showDriverName();
  });
  input.addEventListener("keydown", (e) => e.stopPropagation()); // typing "f" must not go full screen

  const open = () => {
    box.classList.remove("hidden");
    fetch("/about").then((r) => r.json()).then((a) => setText("about-version", a.version)).catch(() => {});
  };
  const close = () => box.classList.add("hidden");
  $("about-btn").addEventListener("click", open);
  $("about-close").addEventListener("click", close);
  box.addEventListener("click", (e) => { if (e.target === box) close(); });
  document.addEventListener("keydown", (e) => { if (e.key === "Escape") close(); });
}
buildAbout();
showDriverName();


// ---------- session summary ----------
// Shows by itself when the car has stopped for a while or the game stopped
// sending data, and when you press "End session". It never stops the app:
// close it and keep driving.
const STOPPED_SECONDS = 30;   // car standing still (or in the menus) this long
const NO_DATA_SECONDS = 15;   // no data from the PS5 this long
let stoppedSince = null;
let summaryDismissed = false;   // closed by hand: wait until the car drives again

function buildSummary() {
  const box = document.createElement("div");
  box.className = "modal hidden";
  box.id = "summary";
  box.innerHTML = `
  <div class="modal-box summary-box" role="dialog" aria-labelledby="sum-title">
    <button class="modal-close" id="sum-close" title="Close (Esc)">×</button>
    <div>
      <span class="label" id="sum-why">Session summary</span>
      <h2 id="sum-title">Session summary</h2>
      <span class="sub" id="sum-car"></span>
    </div>
    <div class="sum-stats" id="sum-stats"></div>
    <div class="sum-cols">
      <div><span class="label">Laps</span><ol class="sum-laps" id="sum-laps"></ol></div>
      <div><span class="label">Where to find time</span><ol class="sum-corners" id="sum-corners"></ol></div>
    </div>
    <div class="sum-actions"><button class="btn" id="sum-keep">Keep driving</button></div>
  </div>`;
  document.body.appendChild(box);
  const close = () => { box.classList.add("hidden"); summaryDismissed = true; };
  $("sum-close").addEventListener("click", close);
  $("sum-keep").addEventListener("click", close);
  box.addEventListener("click", (e) => { if (e.target === box) close(); });
  document.addEventListener("keydown", (e) => { if (e.key === "Escape" && !box.classList.contains("hidden")) close(); });
  $("end-btn").addEventListener("click", () => showSummary("You ended the session"));
}

function showSummary(why) {
  const s = lastState;
  setText("sum-why", why);
  if (!s || !s.laps.length) {
    setText("sum-car", "");
    $("sum-stats").innerHTML = '<p class="muted">No full laps yet. Drive at least one lap to see a summary.</p>';
    $("sum-laps").innerHTML = ""; $("sum-corners").innerHTML = "";
    $("summary").classList.remove("hidden");
    return;
  }
  const e = s.engineer;
  const name = driverName();
  setText("sum-title", name ? `${name}'s session` : "Session summary");
  setText("sum-car", `${s.car.maker} ${s.car.name} · ${s.laps.length} lap${s.laps.length === 1 ? "" : "s"}`);
  const stat = (label, value, sub, cls = "") =>
    `<div><span class="label">${label}</span><span class="num ${cls}">${value}</span><span class="sub">${sub}</span></div>`;
  $("sum-stats").innerHTML = [
    stat("Best lap", fmtLap(s.best_ms), "your fastest", "purple"),
    stat("Theoretical best", e.theoretical_best != null ? fmtLap(e.theoretical_best * 1000) : "-:--.---",
      e.theoretical_best != null && s.best_ms ? `${Math.max(0, s.best_ms / 1000 - e.theoretical_best).toFixed(2)} s still to find` : "best sectors added together", "potential"),
    stat("Average", e.average_lap != null ? fmtLap(e.average_lap * 1000) : "-:--.---", "clean laps"),
    stat("Consistency", e.consistency != null ? `±${e.consistency.toFixed(2)} s` : "-", e.consistency != null ? "lap times vary by" : "needs 2 clean laps"),
    stat("Top speed", `${Math.round(s.top_speed)}`, "km/h"),
  ].join("");

  $("sum-laps").innerHTML = s.laps.map((l) => {
    const best = l.ms === s.best_ms;
    const diff = best ? "best" : fmtDelta((l.ms - s.best_ms) / 1000);
    return `<li class="${best ? "best" : ""}"><span>Lap ${l.lap}</span><b class="num">${fmtLap(l.ms)}</b><i class="num">${diff}</i></li>`;
  }).join("");

  const by = new Map();
  for (const r of records) { if (!by.has(r.n)) by.set(r.n, []); by.get(r.n).push(r.c.time_delta); }
  const worst = [...by.entries()].map(([n, ds]) => [n, ds.reduce((a, b) => a + b, 0) / ds.length])
    .filter(([, avg]) => avg > 0.02).sort((a, b) => b[1] - a[1]).slice(0, 3);
  $("sum-corners").innerHTML = worst.length
    ? worst.map(([n, avg]) => `<li><span>Corner ${n}</span><b class="num bad">+${avg.toFixed(2)} s</b><i>avg</i></li>`).join("")
    : '<li class="muted">No corner cost you time against your best lap.</li>';
  $("summary").classList.remove("hidden");
}

// Checks once a second whether the session looks finished.
setInterval(() => {
  const s = lastState;
  if (!s) return;
  const moving = s.on_track && !s.paused && s.speed > 5;
  if (moving) { stoppedSince = null; if (s.speed > 30) summaryDismissed = false; return; }
  const now = Date.now();
  if (stoppedSince == null) stoppedSince = now;
  const open = !$("summary").classList.contains("hidden");
  if (open || summaryDismissed || !s.laps.length) return;
  if (now - lastPacketAt > NO_DATA_SECONDS * 1000) showSummary("The game stopped sending data");
  else if (now - stoppedSince > STOPPED_SECONDS * 1000) showSummary("The car has stopped");
}, 1000);
buildSummary();
