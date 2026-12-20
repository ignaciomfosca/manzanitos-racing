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


// The tyre window comes from Settings: the compound you picked, adjusted by
// what the app learned from your fast laps. "Not sure" fits all tyres.
let tyreWindow = { low: 65, high: 95, name: "Not sure", compound: "" };
function tyreColor(c) {
  // cold blue -> working green -> hot amber -> too hot red
  const { low, high } = tyreWindow;
  const stops = [[low - 10, [77, 163, 255]], [low, [47, 213, 138]], [high, [47, 213, 138]], [high + 7, [255, 176, 32]], [high + 15, [255, 79, 90]]];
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
const fmtWindow = (w) => `${Math.round(w.low)}–${Math.round(w.high)} °C`;
function escHtml(v) {
  return String(v).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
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
  es.addEventListener("status", (e) => {
    status = JSON.parse(e.data); renderStatus();
    if (status.settings_version !== loadedSettingsVersion) loadSettings();
  });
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
    <button class="fs" id="settings-btn" title="Recordings and tyres">Settings</button>
    <button class="fs" id="about-btn" title="About the app">About</button>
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


// ---------- settings: recordings and tyres ----------
// Saved by the app on the computer that runs it (not in this browser), so
// the laptop, a phone and a tablet all share them. The first time the app
// opens, and after each update, the same questions show as a setup.
let settingsData = null;        // what /settings sent
let loadedSettingsVersion = null;
let draft = null;               // changes not saved yet
let setupShownFor = null;

async function loadSettings() {
  try {
    const r = await fetch("/settings");
    settingsData = await r.json();
  } catch (e) { return; }
  loadedSettingsVersion = settingsData.settings_version;
  tyreWindow = settingsData.tyre_window;
  showTyreWindow();
  if (typeof onSettings === "function") onSettings(settingsData);
  if (settingsData.setup_needed && setupShownFor !== settingsData.version && $("settings").classList.contains("hidden")) {
    setupShownFor = settingsData.version;
    openSettings("setup");
  }
}

async function postSettings(path, change) {
  const r = await fetch(path, {
    method: "POST",
    headers: { "Content-Type": "application/json", "X-Manzanitos": "1" },
    body: JSON.stringify(change),
  });
  if (!r.ok) throw new Error(`HTTP ${r.status}`);
  return r.json();
}

// Every "Tyres" label on the screens shows the compound and its window.
// Click it to change the compound.
// Short, like the game's own labels: "RM · 70–100 °C" for Racing Medium
const tyreWindowLabel = () => (tyreWindow.compound ? `${tyreWindow.compound} · ` : "Pick tyres · ") + fmtWindow(tyreWindow);
function showTyreWindow() {
  const label = tyreWindowLabel();
  document.querySelectorAll(".tyre-window").forEach((el) => {
    if (el.textContent !== label) el.textContent = label;
    el.title = `${tyreWindow.name}: works best at ${fmtWindow(tyreWindow)}. Click to change.`;
  });
}
document.addEventListener("click", (e) => {
  if (e.target.closest(".tyre-window")) openSettings("tyres");
});

const MB = 1e6;
function fmtBytes(b) {
  if (b >= 1e9) return `${(b / 1e9).toFixed(1)} GB`;
  if (b >= 10 * MB) return `${Math.round(b / MB)} MB`;
  return `${(b / MB).toFixed(1)} MB`;
}
const plural = (n, word) => `${n} ${word}${n === 1 ? "" : "s"}`;

function buildSettings() {
  const box = document.createElement("div");
  box.className = "modal hidden";
  box.id = "settings";
  box.innerHTML = `
  <div class="modal-box settings-box" role="dialog" aria-labelledby="set-title">
    <button class="modal-close" id="set-close" title="Close (Esc)">×</button>
    <div>
      <span class="label" id="set-kicker">Settings</span>
      <h2 id="set-title">Settings</h2>
      <p class="sub" id="set-intro"></p>
    </div>
    <section class="set-section" id="set-rec"></section>
    <section class="set-section" id="set-tyres"></section>
    <div class="set-actions">
      <span class="set-warn" id="set-warn"></span>
      <button class="btn ghost" id="set-cancel">Cancel</button>
      <button class="btn" id="set-save">Save</button>
    </div>
  </div>`;
  document.body.appendChild(box);
  $("set-close").addEventListener("click", closeSettings);
  $("set-cancel").addEventListener("click", closeSettings);
  box.addEventListener("click", (e) => { if (e.target === box) closeSettings(); });
  document.addEventListener("keydown", (e) => { if (e.key === "Escape" && !box.classList.contains("hidden")) closeSettings(); });
  $("set-save").addEventListener("click", saveSettings);
  // One listener for every choice button in the box
  box.addEventListener("click", (e) => {
    const b = e.target.closest("[data-set]");
    if (!b || !draft) return;
    let value = b.dataset.value;
    if (value === "true" || value === "false") value = value === "true";
    else if (/^[0-9]+$/.test(value)) value = Number(value);
    draft[b.dataset.set] = value;
    if (b.dataset.set === "compound") draft.reset_learning = false;
    renderSettings();
  });
  $("settings-btn").addEventListener("click", () => openSettings());
}

let settingsMode = "settings";
function openSettings(mode = "settings") {
  if (!settingsData) { loadSettings().then(() => settingsData && openSettings(mode)); return; }
  settingsMode = mode === "setup" ? "setup" : "settings";
  draft = { ...settingsData.settings, reset_learning: false };
  $("settings").classList.remove("hidden");
  renderSettings();
  if (mode === "tyres") $("set-tyres").scrollIntoView({ block: "start" });
}
function closeSettings() {
  // Closing the setup counts as "seen", with the settings as they were
  if (settingsMode === "setup") postSettings("/settings", { setup_seen: true }).catch(() => {});
  $("settings").classList.add("hidden");
  draft = null;
}

async function saveSettings() {
  const btn = $("set-save");
  btn.disabled = true;
  try {
    settingsData = await postSettings("/settings", { ...draft, setup_seen: true });
    loadedSettingsVersion = null; // reload with the next status
    tyreWindow = settingsData.tyre_window;
    showTyreWindow();
    $("settings").classList.add("hidden");
    draft = null;
  } catch (e) {
    setText("set-warn", "Could not save. Is the app still running?");
  } finally {
    btn.disabled = false;
  }
}

function choice(key, value, label, extra = "") {
  const on = draft[key] === value;
  return `<button class="seg${on ? " on" : ""}" data-set="${key}" data-value="${value}" ${extra}>${label}</button>`;
}

function renderSettings() {
  if (!draft) return;
  const d = settingsData;
  const setup = settingsMode === "setup";
  setText("set-kicker", setup ? (d.first_launch ? "Welcome" : `Updated to version ${d.version}`) : "Settings");
  setText("set-title", setup ? (d.first_launch ? "Before you drive" : "Check your settings") : "Settings");
  setText("set-intro", setup
    ? (d.first_launch
      ? "Two quick choices. You can change them any time with the Settings button at the top."
      : "The app was updated. Here are your settings, in case you want to change something.")
    : "Saved on this computer, so every screen and phone uses the same settings.");
  $("set-save").textContent = setup ? "Save and start" : "Save";

  // Recordings
  let rec = `<div class="set-head"><span class="label">Recordings</span></div>`;
  if (!d.can_record) {
    rec += `<p class="sub">Recording is turned off for this run (the --no-record option).</p>`;
  } else {
    rec += `<div class="set-row"><div><b>Save my sessions</b><span class="sub">A recording lets you watch a session again later. About 25 MB per hour of driving.</span></div>
      <div class="segs">${choice("record", true, "On")}${choice("record", false, "Off")}</div></div>`;
    if (draft.record) {
      const ruleSegs = `${choice("cleanup", "days", "By age")}${choice("cleanup", "size", "By space")}${choice("cleanup", "never", "Never")}`;
      let sub = "";
      if (draft.cleanup === "days") sub = `<div class="segs">${d.day_choices.map((n) => choice("days", n, `${n} days`)).join("")}</div><span class="sub">Recordings older than this are deleted.</span>`;
      if (draft.cleanup === "size") sub = `<div class="segs">${d.gb_choices.map((n) => choice("gb", n, `${n} GB`)).join("")}</div><span class="sub">When all recordings pass this, the oldest are deleted first.</span>`;
      if (draft.cleanup === "never") sub = `<span class="sub">Nothing is deleted. Recordings keep growing, so check the folder now and then.</span>`;
      rec += `<div class="set-row col"><div><b>Clean up old recordings</b></div><div class="segs">${ruleSegs}</div>${sub}</div>`;
      rec += `<div class="set-row"><div><b>Keep best laps forever</b><span class="sub">The fastest lap of every session is saved on its own (about 1 MB) and never cleaned up.</span></div>
        <div class="segs">${choice("keep_best", true, "On")}${choice("keep_best", false, "Off")}</div></div>`;
    } else {
      rec += `<p class="sub">Nothing new is saved. Recordings you already have stay in the folder.</p>`;
    }
    const r = d.recordings;
    if (r) {
      let now = `${plural(r.count, "recording")}, ${fmtBytes(r.bytes)}`;
      if (r.best_count) now += ` · ${plural(r.best_count, "best lap")}, ${fmtBytes(r.best_bytes)}`;
      let last = "";
      const lc = d.last_cleanup;
      if (lc && (lc.report.compressed || lc.report.deleted)) {
        const parts = [];
        if (lc.report.compressed) parts.push(`${plural(lc.report.compressed, "recording")} compressed (saved ${fmtBytes(lc.report.saved_bytes)}, nothing lost)`);
        if (lc.report.deleted) parts.push(`${lc.report.deleted} deleted (${fmtBytes(lc.report.freed_bytes)})`);
        last = `<span>Last cleanup at ${escHtml(lc.when)}: ${parts.join(", ")}.</span>`;
      }
      rec += `<div class="set-info"><span>Now: ${now}</span>${last}<span class="path" title="Recordings folder">${escHtml(r.folder)}</span></div>`;
    }
  }
  setHtml("set-rec", rec);

  // Tyres
  const groups = [];
  for (const c of d.compounds) {
    let g = groups.find((x) => x.name === c.group);
    if (!g) groups.push(g = { name: c.group, items: [] });
    g.items.push(c);
  }
  const short = (c) => c.name.replace(/^(Comfort|Sports|Racing) /, "");
  let ty = `<div class="set-head"><span class="label">Tyres</span></div>
    <div class="set-row col"><div><b>Which tyres are on the car?</b><span class="sub">GT7 does not send this, so pick it here. It sets when a tyre shows as cold (blue), working (green) or hot (amber, then red).</span></div>
    <div class="tyre-groups">${groups.map((g) => `<div class="tyre-group"><span class="label">${g.name}</span><div class="segs">${g.items.map((c) => choice("compound", c.code, short(c))).join("")}</div></div>`).join("")}
      <div class="tyre-group"><span class="label">&nbsp;</span><div class="segs">${choice("compound", "", "Not sure")}</div></div></div></div>`;
  const pick = d.compounds.find((c) => c.code === draft.compound);
  const w = pick ? pick.window : { low: 65, high: 95, base_low: 65, base_high: 95, learned_laps: 0, shift: 0, name: "Not sure" };
  const learned = pick && !draft.reset_learning ? w : { ...w, low: w.base_low, high: w.base_high, learned_laps: 0, shift: 0 };
  let how;
  if (!pick) how = "Not sure: one window that fits all tyres. Pick the compound for a sharper one, and the app learns it from your fast laps.";
  else if (!learned.learned_laps) how = `Starts at ${fmtWindow(learned)}. The app fine-tunes it from your fast laps (within 1 % of your best).`;
  else {
    const sh = learned.shift === 0 ? "no change yet" : `${learned.shift > 0 ? "+" : "−"}${Math.abs(learned.shift)} °C`;
    how = `Learned from ${plural(learned.learned_laps, "fast lap")}: ${sh} from the starting ${fmtWindow({ low: w.base_low, high: w.base_high })}.`;
  }
  ty += `<div class="set-row col"><div class="win-title"><b>${pick ? escHtml(pick.name) : "Not sure"}</b><span class="num">works best at ${fmtWindow(learned)}</span></div>
    ${windowBar(learned)}
    <span class="sub">${how}</span>
    ${pick && learned.learned_laps ? `<button class="linkish" data-set="reset_learning" data-value="true">Forget what was learned for ${escHtml(pick.name)}</button>` : ""}</div>`;
  setHtml("set-tyres", ty);

  setText("set-warn", "");
  if (d.can_record) previewCleanup();
}

// A strip from 30 to 120 °C with the same colors the tyres use.
function windowBar(w) {
  const lo = 30, hi = 120, pct = (t) => `${((Math.min(hi, Math.max(lo, t)) - lo) / (hi - lo) * 100).toFixed(1)}%`;
  const stops = [[w.low - 10, "var(--cold)"], [w.low, "var(--throttle)"], [w.high, "var(--throttle)"], [w.high + 7, "var(--amber)"], [w.high + 15, "var(--brake)"]];
  const grad = stops.map(([t, c]) => `${c} ${pct(t)}`).join(", ");
  const ticks = [40, 60, 80, 100, 120].map((t) => `<i style="left:${pct(t)}">${t}</i>`).join("");
  return `<div class="win-bar"><div class="win-grad" style="background:linear-gradient(90deg, ${grad})"></div>
    <div class="win-box" style="left:${pct(w.low)};right:calc(100% - ${pct(w.high)})"></div><div class="win-ticks">${ticks}</div></div>`;
}

// Before saving, say how many recordings the new rule would delete right away.
let previewSeq = 0;
async function previewCleanup() {
  const seq = ++previewSeq;
  try {
    const p = await postSettings("/settings/preview", { ...draft, setup_seen: true });
    if (seq !== previewSeq || !draft) return;
    setText("set-warn", p.count ? `Saving deletes ${plural(p.count, "recording")} (${fmtBytes(p.bytes)}) now.` : "");
  } catch (e) { /* the preview is only a hint */ }
}

buildSettings();
loadSettings();
