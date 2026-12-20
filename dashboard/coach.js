// Coach screen: a second screen for the driver, read in a quick glance on a
// straight. It answers three questions: am I faster than my best lap, what is
// the next corner and what should I do there, and where do I lose the most time.

let state = null;
function onState(s) {
  state = s;
  trackCorners(s);
}

const signed = (v, digits = 0) => (v > 0 ? "+" : v < 0 ? "−" : "") + Math.abs(v).toFixed(digits);
const cls = (dt) => (dt == null || Math.abs(dt) < 0.02 ? "" : dt < 0 ? "good" : "bad");

// One plain sentence: the biggest thing to change in this corner.
function tipFor(c) {
  if (c.time_delta <= -0.02) return { text: `Last time you gained ${Math.abs(c.time_delta).toFixed(2)} s here. Do it again.`, kind: "good" };
  const options = [];
  if (c.exit_delta != null && c.exit_delta < -2)
    options.push([Math.abs(c.exit_delta) * 1.2, `Throttle sooner: your exit was ${Math.abs(c.exit_delta).toFixed(0)} km/h slower`]);
  if (c.min_delta != null && c.min_delta < -2)
    options.push([Math.abs(c.min_delta), `Carry more speed: ${Math.abs(c.min_delta).toFixed(0)} km/h slower in the middle`]);
  if (c.brake_later_m != null && c.brake_later_m < -5)
    options.push([Math.abs(c.brake_later_m) / 3, `Brake later: you braked ${Math.abs(c.brake_later_m).toFixed(0)} m earlier than on your best lap`]);
  if (c.brake_later_m != null && c.brake_later_m > 5 && c.min_delta != null && c.min_delta < -2)
    options.push([c.brake_later_m / 3 + 1, `You braked ${c.brake_later_m.toFixed(0)} m later but lost speed: brake a bit earlier`]);
  if (!options.length) return { text: "Close to your best here. Keep it clean.", kind: "" };
  options.sort((a, b) => b[0] - a[0]);
  return { text: options[0][1], kind: "bad" };
}

// What happened in a corner, as short colored facts.
function whyFor(c) {
  const facts = [];
  if (c.brake_later_m != null && Math.abs(c.brake_later_m) >= 3)
    facts.push([`Braked ${Math.abs(c.brake_later_m).toFixed(0)} m ${c.brake_later_m > 0 ? "later" : "earlier"}`, ""]);
  else if (c.brake_later_m != null) facts.push(["Same braking point", ""]);
  if (c.min_delta != null) facts.push([`Middle ${signed(c.min_delta)} km/h`, Math.abs(c.min_delta) < 1 ? "" : c.min_delta > 0 ? "good" : "bad"]);
  if (c.exit_delta != null) facts.push([`Exit ${signed(c.exit_delta)} km/h`, Math.abs(c.exit_delta) < 1 ? "" : c.exit_delta > 0 ? "good" : "bad"]);
  return facts.map(([t, k]) => `<span class="${k}">${t}</span>`).join("");
}

// ---------- panels ----------
function renderDelta(s) {
  setText("lap-no", String(Math.max(s.lap, 0)));
  setText("lap-time", fmtLap(s.lap_time * 1000));
  const panel = $("c-delta-panel");
  const d = s.delta;
  setText("delta", d == null ? "-.--" : (d < 0 ? "−" : "+") + Math.abs(d).toFixed(2));
  $("delta").className = "c-delta-value num " + (d == null ? "" : d < 0 ? "good" : "bad");
  panel.classList.toggle("ahead", d != null && d < 0);
  panel.classList.toggle("behind", d != null && d >= 0);
  let sub = "Drive one full lap: it becomes your reference.";
  if (s.best_ms) {
    sub = `Best ${fmtLap(s.best_ms)}`;
    if (s.predicted != null) sub = `On pace for ${fmtLap(s.predicted * 1000)} · ${sub.toLowerCase()}`;
  }
  const theo = s.engineer.theoretical_best;
  setText("theo", theo != null ? fmtLap(theo * 1000) : "-:--.---");
  setText("theo-sub", theo != null && s.best_ms
    ? `${Math.max(0, s.best_ms / 1000 - theo).toFixed(2)} s faster than your best lap`
    : "your best sectors added together");
  setText("delta-sub", sub);
}

// The next corner ahead of the car, and how far away it is.
function nextCorner(s, e) {
  if (!e.corners.length || !e.lap_length) return null;
  const d = s.distance;
  for (let i = 0; i < e.corners.length; i++) if (e.corners[i] > d) return { n: i + 1, m: e.corners[i] - d };
  return { n: 1, m: e.lap_length - d + e.corners[0] };
}

function renderNext(s, e) {
  const nx = nextCorner(s, e);
  if (!nx) {
    setText("next-name", "-"); setText("next-dist", "");
    setText("next-tip", "Corners show up after your first full lap.");
    $("next-tip").className = "c-tip muted"; setText("next-ref", "");
    return nx;
  }
  setText("next-name", `Corner ${nx.n}`);
  setText("next-dist", `in ${Math.max(0, Math.round(nx.m / 10) * 10)} m`);
  // Advice from the last time you drove this corner (on an earlier lap)
  const past = records.filter((r) => r.n === nx.n && r.lap < s.lap).pop();
  const tip = past ? tipFor(past.c) : { text: "No tip yet: take it once more and compare with your best.", kind: "muted" };
  setText("next-tip", tip.text);
  $("next-tip").className = "c-tip " + tip.kind;
  const ref = e.corner_refs && e.corner_refs[nx.n - 1];
  let refText = "";
  if (ref) {
    const parts = [];
    if (ref.brake_m != null) parts.push(`brake ${Math.round(ref.brake_m)} m before`);
    parts.push(`slowest ${Math.round(ref.min_kmh)} km/h`, `exit ${Math.round(ref.exit_kmh)} km/h`);
    refText = "Best lap: " + parts.join(" · ");
  }
  setText("next-ref", refText);
  return nx;
}

function renderLast() {
  const r = records[records.length - 1];
  if (!r) {
    setText("last-name", "-"); setText("last-delta", "");
    const box = $("last-why");
    if (box.dataset.html !== "x") { box.innerHTML = '<span class="muted">After each corner you see here how it went.</span>'; box.dataset.html = "x"; }
    return;
  }
  setText("last-name", `Corner ${r.n}`);
  setText("last-delta", `${signed(r.c.time_delta, 2)} s`);
  $("last-delta").className = "num c-last-delta " + cls(r.c.time_delta);
  const html = whyFor(r.c);
  const box = $("last-why");
  if (box.dataset.html !== html) { box.innerHTML = html; box.dataset.html = html; }
}

// Corners where you lose time on average, worst first.
function renderFocus(e) {
  const by = new Map();
  for (const r of records) {
    if (!by.has(r.n)) by.set(r.n, []);
    by.get(r.n).push(r.c);
  }
  const rows = [...by.entries()].map(([n, cs]) => {
    const avg = cs.reduce((a, c) => a + c.time_delta, 0) / cs.length;
    return { n, avg, laps: cs.length, tip: tipFor(cs[cs.length - 1]) };
  }).filter((x) => x.avg > 0.02).sort((a, b) => b.avg - a.avg).slice(0, 3);

  let html;
  if (!records.length) html = '<li class="empty">Shows up once you drive corners against your best lap.</li>';
  else if (!rows.length) html = '<li class="empty">No corner is costing you time. Nice driving.</li>';
  else {
    const worst = rows[0].avg;
    html = rows.map((x) =>
      `<li><span class="fn">Corner ${x.n}</span><span class="fbar"><i style="width:${Math.max(8, (x.avg / worst) * 100)}%"></i></span>` +
      `<b class="num bad">+${x.avg.toFixed(2)} s</b><span class="ftip">${x.tip.text}</span></li>`).join("");
  }
  setHtml("focus", html);
}

function renderChips(s, e, nx) {
  setHtml("chips", cornerChips(s, e.corner_count, nx && nx.n));
}

// ---------- main loop ----------
function frame() {
  const s = state;
  if (s) {
    const e = s.engineer;
    renderDelta(s);
    const nx = renderNext(s, e);
    renderLast(); renderFocus(e); renderChips(s, e, nx);
  }
  requestAnimationFrame(frame);
}

connect(onState);
requestAnimationFrame(frame);
