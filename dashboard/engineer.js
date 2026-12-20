// Engineer screen: what GT7's own screen does not show.
// Every lap is compared to your best lap, piece by piece.

let state = null;
function onState(s) { state = s; trackCorners(s); }

const sum = (xs) => xs.reduce((a, b) => a + b, 0);
const fmtSec = (s) => (s == null ? "-" : s >= 60 ? fmtLap(s * 1000) : s.toFixed(3));
const signed = (v, digits = 0, unit = "") =>
  v == null ? "" : (v > 0 ? "+" : v < 0 ? "−" : "") + Math.abs(v).toFixed(digits) + unit;

// Green when you gained time, red when you lost it. 0.15 s in one piece = full color.
function deltaColor(dt, alpha = 1) {
  if (dt == null) return `rgba(58,64,73,${alpha})`;
  const k = Math.min(Math.abs(dt) / 0.15, 1);
  if (Math.abs(dt) < 0.01) return `rgba(125,133,144,${alpha})`;
  const [r, g, b] = dt < 0 ? [47, 213, 138] : [255, 79, 90];
  const mix = (c) => Math.round(125 + (c - 125) * (0.35 + 0.65 * k));
  return `rgba(${mix(r)},${mix(g)},${mix(b)},${alpha})`;
}
function deltaClass(dt) { return dt == null || Math.abs(dt) < 0.005 ? "" : dt < 0 ? "good" : "bad"; }

// ---------- map: where the time goes ----------
function drawTimeMap(s, e) {
  const [ctx, w, h] = prepCanvas($("tmap"));
  if (track.length < 10 || !e.lap_length) {
    ctx.fillStyle = COLORS.dim; ctx.font = "14px -apple-system, sans-serif"; ctx.textAlign = "center";
    ctx.fillText("Drive one full lap: it becomes your reference.", w / 2, h / 2);
    return;
  }
  const P = fitTrack(track, w, h, 24);
  const step = e.lap_length / e.mini_count;
  const miniOf = (d) => Math.min(e.mini_count - 1, Math.floor(d / step));

  ctx.lineJoin = "round"; ctx.lineCap = "round";
  ctx.beginPath();
  track.forEach((p, i) => { const [a, b] = P(p); i ? ctx.lineTo(a, b) : ctx.moveTo(a, b); });
  ctx.closePath();
  ctx.strokeStyle = "#1b1f25"; ctx.lineWidth = 16; ctx.stroke();

  // One stroke per mini-sector: this lap where driven, last lap (faded) elsewhere
  let i = 0;
  while (i < track.length - 1) {
    const k = miniOf(track[i][2]);
    let j = i;
    while (j < track.length - 1 && miniOf(track[j + 1][2]) === k) j++;
    const live = e.mini_live[k];
    const color = live != null ? deltaColor(live) : deltaColor(e.mini_last[k], 0.35);
    ctx.beginPath();
    for (let n = i; n <= Math.min(j + 1, track.length - 1); n++) {
      const [a, b] = P(track[n]); n === i ? ctx.moveTo(a, b) : ctx.lineTo(a, b);
    }
    ctx.strokeStyle = color; ctx.lineWidth = live != null ? 8 : 6; ctx.stroke();
    i = j + 1;
  }

  // Sector lines and corner numbers
  ctx.font = "600 11px -apple-system, sans-serif"; ctx.textAlign = "center"; ctx.textBaseline = "middle";
  const near = (d) => track.reduce((best, p) => (Math.abs(p[2] - d) < Math.abs(best[2] - d) ? p : best), track[0]);
  for (let sct = 1; sct < 3; sct++) {
    const [a, b] = P(near((e.lap_length * sct) / 3));
    ctx.beginPath(); ctx.arc(a, b, 3, 0, Math.PI * 2); ctx.fillStyle = COLORS.text; ctx.fill();
    ctx.fillStyle = COLORS.muted; ctx.fillText(`S${sct + 1}`, a + 16, b - 10);
  }
  // Corner numbers sit just beside the track, on the outside, so they do not cover the colors
  const [mx, my] = (() => { let x = 0, y = 0; track.forEach((p) => { const [a, b] = P(p); x += a; y += b; }); return [x / track.length, y / track.length]; })();
  e.corners.forEach((d, n) => {
    const i = track.indexOf(near(d));
    const [pa, pb] = P(track[Math.max(0, i - 2)]), [qa, qb] = P(track[Math.min(track.length - 1, i + 2)]);
    let [nx, ny] = [-(qb - pb), qa - pa];
    const len = Math.hypot(nx, ny) || 1; nx /= len; ny /= len;
    const [ta, tb] = P(track[i]);
    if ((ta - mx) * nx + (tb - my) * ny < 0) { nx = -nx; ny = -ny; }
    const [a, b] = [ta + nx * 17, tb + ny * 17];
    ctx.beginPath(); ctx.arc(a, b, 9, 0, Math.PI * 2); ctx.fillStyle = "#0a0b0d"; ctx.fill();
    ctx.strokeStyle = COLORS.dim; ctx.lineWidth = 1; ctx.stroke();
    ctx.fillStyle = COLORS.text; ctx.fillText(String(n + 1), a, b + 0.5);
  });

  const [cx, cz] = P(s.pos);
  ctx.beginPath(); ctx.arc(cx, cz, 10, 0, Math.PI * 2); ctx.fillStyle = "rgba(232,66,59,0.25)"; ctx.fill();
  ctx.beginPath(); ctx.arc(cx, cz, 5.5, 0, Math.PI * 2); ctx.fillStyle = COLORS.brand; ctx.fill();
}

// ---------- sectors ----------
function renderSectors(s, e) {
  setText("lap-no", String(Math.max(s.lap, 0)));
  const d = $("delta");
  setText("delta", s.delta == null ? "-.---" : fmtDelta(s.delta));
  d.className = "num " + deltaClass(s.delta);

  const per = e.mini_count / 3;
  const html = e.sectors.map((sec, i) => {
    const best = e.sectors_best_lap[i];
    const ever = e.sectors_best_ever[i];
    let time = "-", cls = "", dl = "", dlc = "";
    if (sec) {
      time = fmtSec(sec.time);
      cls = sec.done ? "" : "running";
      const part = e.mini_live.slice(i * per, (i + 1) * per).filter((x) => x != null);
      if (part.length && best != null) {
        const v = sum(part);
        dl = fmtDelta(v); dlc = sec.done ? deltaClass(v) : "";
      }
    }
    const active = sec && !sec.done ? " active" : "";
    return `<div class="sector${active}"><span class="sname">S${i + 1}</span><span class="stime num ${cls}">${time}</span>` +
      `<span class="sdelta num ${dlc}">${dl}</span>` +
      `<span class="sbest">best lap ${fmtSec(best)} · best ever <b class="num">${fmtSec(ever)}</b></span></div>`;
  }).join("");
  const box = $("sectors");
  if (box.dataset.html !== html) { box.innerHTML = html; box.dataset.html = html; }

  setText("theo", e.theoretical_best != null ? fmtLap(e.theoretical_best * 1000) : "-:--.---");
  setText("best", fmtLap(s.best_ms));
  setText("best-gap", e.theoretical_best != null && s.best_ms
    ? `${Math.max(0, s.best_ms / 1000 - e.theoretical_best).toFixed(3)} s left on the table` : "");
  setText("avg", e.average_lap != null ? fmtLap(e.average_lap * 1000) : "-:--.---");
  setText("cons", e.consistency != null ? `±${e.consistency.toFixed(2)} s` : "-");
  setText("cons-sub", e.consistency != null ? "lap times vary by" : "shows after 2 clean laps");
  setText("avg-sub", e.average_lap != null ? "clean laps" : "shows after 1 clean lap");
}

// ---------- corner ----------
function renderCorner(e) {
  const c = e.corner;
  setText("corner-of", e.corner_count ? `${e.corner_count} corners found` : "");
  if (!c) {
    setText("corner-name", "-"); setText("corner-delta", "");
  } else {
    setText("corner-name", `Corner ${c.n}`);
    const cd = $("corner-delta");
    setText("corner-delta", c.time_delta == null ? "" : fmtDelta(c.time_delta) + " s");
    cd.className = "corner-delta num " + deltaClass(c.time_delta);

    const brake = c.brake_later_m == null ? "No braking"
      : Math.abs(c.brake_later_m) < 3 ? "Same spot"
      : `${Math.abs(c.brake_later_m).toFixed(0)} m ${c.brake_later_m > 0 ? "later" : "earlier"}`;
    const rows = [
      ["Braking point", brake, "", c.best.brake_m != null ? `best: ${c.best.brake_m.toFixed(0)} m before` : ""],
      ["Slowest point", `${c.now.min_kmh.toFixed(0)} km/h`, c.min_delta, `best: ${c.best.min_kmh.toFixed(0)}`],
      ["Exit speed", `${c.now.exit_kmh.toFixed(0)} km/h`, c.exit_delta, `best: ${c.best.exit_kmh.toFixed(0)}`],
    ];
    const html = rows.map(([what, verdict, diff, vs]) => {
      const dcls = diff == null || Math.abs(diff) < 1 ? "" : diff > 0 ? "good" : "bad";
      const dtxt = diff == null || diff === "" ? "" : ` <span class="${dcls}">${signed(diff)}</span>`;
      return `<div class="corner-row"><span class="what">${what}</span><span class="verdict">${verdict}${dtxt}</span><span class="vs">${vs}</span></div>`;
    }).join("");
    const box = $("corner-rows");
    if (box.dataset.html !== html) { box.innerHTML = html; box.dataset.html = html; }
  }

  const next = (() => { for (let i = 0; i < e.corners.length; i++) if (e.corners[i] > state.distance) return i + 1; return e.corners.length ? 1 : null; })();
  setHtml("chips", cornerChips(state, e.corner_count, next));

  const lost = e.corners_last_lap.map((x) =>
    `<li><span>Corner ${x.n}</span><b class="num ${deltaClass(x.delta)}">${fmtDelta(x.delta)} s</b></li>`).join("");
  const list = $("lost");
  const html = lost || '<li><span>Needs two full laps</span></li>';
  if (list.dataset.html !== html) { list.innerHTML = html; list.dataset.html = html; }
}

// ---------- tyres, fuel, aids, G ----------
function renderTyres(s, e) {
  s.tyre_temp.forEach((c, i) => {
    const el = $(`tyre-${i}`);
    const [r, g, b] = tyreColor(c);
    el.style.background = `rgba(${r},${g},${b},0.22)`;
    const t = el.querySelector(".ttemp");
    t.textContent = Math.round(c);
    t.style.color = `rgb(${r},${g},${b})`;
    const tr = e.tyre_trend[i];
    const trend = el.querySelector(".ttrend");
    if (tr == null) { trend.textContent = ""; }
    else if (tr > 1) { trend.textContent = `▲ ${tr.toFixed(1)}`; trend.style.color = "var(--amber)"; }
    else if (tr < -1) { trend.textContent = `▼ ${Math.abs(tr).toFixed(1)}`; trend.style.color = "var(--cold)"; }
    else { trend.textContent = "steady"; trend.style.color = "var(--muted)"; }
    const parts = [];
    if (e.locks[i]) parts.push(`${e.locks[i]} lock`);
    if (e.spins[i]) parts.push(`${e.spins[i]} spin`);
    el.querySelector(".tcount").textContent = parts.join(" · ");
  });
}

function renderFuel(s) {
  const has = s.fuel_capacity > 0;
  setText("fuel", has ? `${s.fuel.toFixed(1)} L` : "-");
  // Fuel use is a race setting. When it is off the tank never empties.
  const off = has && s.laps.length && s.fuel_per_lap == null && s.fuel >= s.fuel_capacity;
  setText("fuel-note", off ? "Fuel use is off in this race: the tank stays full." : !has ? "This car sends no fuel data." : s.laps.length ? "" : "Per lap numbers show after your first lap.");
  setText("fuel-lap", s.fuel_per_lap != null ? `${s.fuel_per_lap.toFixed(2)} L` : "-");
  setText("fuel-left", s.fuel_laps != null ? s.fuel_laps.toFixed(1) : "-");
  const last = s.laps.length ? s.laps[s.laps.length - 1].fuel : null;
  setText("fuel-last", last != null && !off ? `${last.toFixed(2)} L` : "-");
}

function renderAids(e) {
  const p = e.prev_lap || {};
  const pct = (v) => (v == null ? "-" : `${v.toFixed(0)}%`);
  setText("locks", String(sum(e.locks))); setText("locks-last", p.locks != null ? String(p.locks) : "");
  setText("spins", String(sum(e.spins))); setText("spins-last", p.spins != null ? String(p.spins) : "");
  setText("tcs", pct(e.tcs_pct)); setText("tcs-last", p.tcs_pct != null ? pct(p.tcs_pct) : "");
  setText("abs", e.abs_pct == null ? "needs ~" : pct(e.abs_pct)); setText("abs-last", p.abs_pct != null ? pct(p.abs_pct) : "");

  const g = e.g_peak, pg = p.g_peak || {};
  const gx = (v) => (v == null ? "" : `${v.toFixed(2)} G`);
  setText("g-lat", gx(g.lateral)); setText("g-lat-last", gx(pg.lateral));
  setText("g-brk", gx(g.braking)); setText("g-brk-last", gx(pg.braking));
  setText("g-acc", gx(g.accel)); setText("g-acc-last", gx(pg.accel));
}

// ---------- main loop ----------
function frame() {
  const s = state;
  if (s) {
    const e = s.engineer;
    drawTimeMap(s, e); renderSectors(s, e); renderCorner(e);
    renderTyres(s, e); renderFuel(s); renderAids(e);
  }
  requestAnimationFrame(frame);
}

connect(onState);
requestAnimationFrame(frame);
