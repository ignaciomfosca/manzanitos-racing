// Driver screen. common.js connects to the server, which sends the car's
// state about 30 times a second. We keep the newest one and draw it on every
// screen refresh.

let state = null;          // newest car state
let trail = [];            // where the car went this lap
let trailLap = null;
const trace = [];          // pedals over time: {t, thr, brk}
const gTrail = [];         // last G-force points
const TRACE_SECONDS = 10;

// ---------- data in ----------
function onState(s) {
  const now = performance.now() / 1000;
  if (state && s.lap < state.lap) { trail = []; track = []; trackVersion = -1; } // restarted
  state = s;
  if (trailLap !== s.lap) { trail = []; trailLap = s.lap; }
  if (s.on_track && !s.paused) {
    const last = trail[trail.length - 1];
    if (!last || Math.hypot(last[0] - s.pos[0], last[1] - s.pos[1]) > 3) trail.push(s.pos);
  }
  trace.push({ t: now, thr: s.throttle, brk: s.brake });
  while (trace.length && now - trace[0].t > TRACE_SECONDS) trace.shift();
  if (s.g) { gTrail.push(s.g); if (gTrail.length > 45) gTrail.shift(); }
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
function renderTiming(s) {
  setText("lap-no", s.total_laps > 0 ? `${s.lap} / ${s.total_laps}` : String(Math.max(s.lap, 0)));
  setText("lap-time", fmtLap(s.lap_time * 1000));

  const d = $("delta");
  setText("delta", fmtDelta(s.delta));
  d.className = "delta-value num" + (s.delta == null ? "" : s.delta < 0 ? " faster" : " slower");
  // The whole panel glows green or red, easy to catch from the corner of your eye
  $("timing").classList.toggle("ahead", s.delta != null && s.delta < 0);
  $("timing").classList.toggle("behind", s.delta != null && s.delta >= 0);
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
  // The shift lights at the top already show the revs, so only the number here
  $("rpm").classList.toggle("hot", s.rpm >= s.rpm_alert[0]);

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
  else if (s.laps.length && s.fuel >= s.fuel_capacity) sub = "fuel use is off in this race";
  else sub = "laps left shows after 1 lap";
  setText("fuel-sub", sub);
  setText("top-speed", String(Math.round(s.top_speed)));
}

// ---------- canvases ----------
function drawMap(s) {
  const [ctx, w, h] = prepCanvas($("map"));
  const outline = track.length > 10 ? track : trail;
  $("map-hint").textContent = track.length > 10 ? "from your best lap" : "map appears after one full lap";
  if (outline.length < 2) return;
  const P = fitTrack(outline, w, h, 14);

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
function frame() {
  const s = state;
  if (s) {
    renderShift(s); renderTiming(s); renderDrive(s); renderPedals(s); renderTyres(s); renderInfo(s);
    drawMap(s); drawTrace(); drawG(s);
  }
  requestAnimationFrame(frame);
}

connect(onState);
requestAnimationFrame(frame);
