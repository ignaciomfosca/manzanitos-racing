// Companion screen: answers the questions a driver asks in a long race, with
// nobody on the radio to ask. Each card is one question with a short, final
// answer, so you never do the math while driving.
//
// Lap numbers follow the game: "lap 10" is the lap you are on now, and "end of
// lap 14" is when you cross the line after it. GT7 does not send tyre wear or
// other cars, so those questions are not here.

const FUEL_MARGIN_LAPS = 0.1;   // keep a little fuel spare in every answer
const TREND_LAPS = 5;           // pace trend looks at this many recent laps
// GT7 does not say which tyre is fitted: the window comes from the compound
// picked in Settings (tyreWindow in common.js). Cold below its low end, hot
// 5 °C past its high end, too hot 15 °C past it (same as the colors).

// How far around the current lap the car is, from 0 (line) to almost 1.
function lapFraction(s) {
  const len = s.engineer.lap_length;
  if (len) return Math.min(0.999, Math.max(0, s.distance / len));
  if (s.best_ms) return Math.min(0.999, (s.lap_time * 1000) / s.best_ms);
  return 0;
}

const fuelOff = (s) => s.fuel_capacity > 0 && s.laps.length > 0 && s.fuel_per_lap == null && s.fuel >= s.fuel_capacity;
const isRace = (s) => s.total_laps > 0;

// Laps still to drive until the flag, counting the part of this lap left.
function lapsToGo(s) {
  if (!isRace(s)) return null;
  return Math.max(0, s.total_laps - (s.lap - 1) - lapFraction(s));
}

// Every card: {q (its title), a (the answer), sub, tone}. tone: good, warn, bad or "" (neutral).
function answers(s) {
  const out = [];
  const f = lapFraction(s);
  const togo = lapsToGo(s);
  const per = s.fuel_per_lap;
  const hasFuel = s.fuel_capacity > 0;

  // 1. Laps to go. The small line is just "lap 10/20".
  const lapOf = isRace(s) ? `Lap ${Math.min(s.lap, s.total_laps)}/${s.total_laps}` : "";
  if (!isRace(s)) out.push({ q: "Laps left", a: "Not applicable", sub: "", tone: "muted" });
  else if (s.lap > s.total_laps) out.push({ q: "Laps left", a: "Finished", sub: lapOf, tone: "good" });
  else out.push({ q: "Laps left", a: s.lap === s.total_laps ? "Last lap" : `${togo.toFixed(1)} laps`, sub: lapOf, tone: s.lap === s.total_laps ? "good" : "" });

  // 2. Fuel to the flag, and how much to save
  if (!hasFuel || fuelOff(s)) out.push({ q: "Fuel", a: "Not applicable", sub: "", tone: "muted" });
  else if (per == null) out.push({ q: "Fuel", a: "After 1 lap", sub: "", tone: "" });
  else {
    const lasts = s.fuel / per;
    const perLap = `${per.toFixed(2)} L/lap`;
    if (togo == null) out.push({ q: "Fuel", a: `${lasts.toFixed(1)} laps`, sub: perLap, tone: lasts < 2 ? "bad" : "" });
    else {
      // What is left in the tank at the flag, in litres and in laps
      const spare = lasts - togo;
      const leftL = s.fuel - togo * per;
      const fmt = (v, d, unit) => `${v >= 0 ? "+" : "−"}${Math.abs(v).toFixed(d)} ${unit}`;
      let tip, tone;
      if (spare >= FUEL_MARGIN_LAPS) { tip = "No saving needed"; tone = "good"; }
      else {
        // litres to save on each remaining lap so the tank lasts to the flag
        const save = ((togo + FUEL_MARGIN_LAPS) * per - s.fuel) / Math.max(togo, 0.1);
        if (save / per <= 0.15) { tip = `Save ${save.toFixed(2)} L/lap`; tone = "warn"; }
        else { tip = "Pit needed"; tone = "bad"; }
      }
      out.push({ q: "Fuel at the flag", fuel: { litres: fmt(leftL, 1, "L"), laps: fmt(spare, 1, "laps"), perLap: `${per.toFixed(2)} L/lap`, tip }, a: "", sub: "", tone });
    }
  }

  // 3. Pit recommendation: only the lap, nothing to read. Fuel decides it
  // (GT7 sends no tyre wear). With fuel use off there is nothing to plan.
  const pit = (a, tone) => out.push({ q: "Pit recommendation", a, sub: "", tone });
  if (!hasFuel || fuelOff(s)) pit("Not applicable", "muted");
  else if (per == null) pit("After 1 lap", "");
  else {
    const lasts = s.fuel / per - FUEL_MARGIN_LAPS;
    const k = Math.floor(lasts - (1 - f));   // full laps after this one
    const pitLap = s.lap + k;
    if (isRace(s) && pitLap >= s.total_laps) pit("No stop", "good");
    else if (k < 0) pit("Pit now", "bad");
    else pit(`End of lap ${pitLap}`, k <= 1 ? "warn" : "");
  }

  // 4. Pace trend over the last few clean laps
  const best = s.best_ms;
  const recent = s.laps.slice(-TREND_LAPS).filter((l) => best && l.ms <= best * 1.07).map((l) => l.ms / 1000);
  // The last laps themselves, newest at the bottom (as many as you have, up to 5)
  const history = s.laps.slice(-TREND_LAPS).map((l) => ({ lap: l.lap, ms: l.ms, best: l.ms === best }));
  if (recent.length < 3) out.push({ q: "Pace trend", a: history.length ? "After 3 laps" : "After 1 lap", sub: "", tone: "", history });
  else {
    // straight line through the lap times: how much they changed from first to last
    const n = recent.length, xm = (n - 1) / 2, ym = recent.reduce((a, b) => a + b, 0) / n;
    let num = 0, den = 0;
    recent.forEach((y, x) => { num += (x - xm) * (y - ym); den += (x - xm) ** 2; });
    const slope = num / den;
    const change = slope * (n - 1);
    // Consistency: how far laps sit from that line, so a smooth improvement
    // still counts as consistent. Root of the mean squared distance.
    const spread = Math.sqrt(recent.reduce((a, y, x) => a + (y - (ym + slope * (x - xm))) ** 2, 0) / n);
    const sub = `${change < 0 ? "−" : "+"}${Math.abs(change).toFixed(2)} s trend · ±${spread.toFixed(2)} s`;
    if (change < -0.15) out.push({ q: "Pace trend", a: "Faster", sub, tone: "good", history });
    else if (change > 0.15) out.push({ q: "Pace trend", a: "Slower", sub, tone: "bad", history });
    else out.push({ q: "Pace trend", a: "Steady", sub, tone: "", history });
  }

  // 5. Best lap, and the theoretical best (your best sectors added together)
  const theo = s.engineer.theoretical_best;
  out.push({ q: "Best lap", best: { lap: best ? fmtLap(best) : "-:--.---", theo: theo != null ? fmtLap(theo * 1000) : "-:--.---" }, a: "", sub: "", tone: "" });

  // 6. Tyre status: the four tyres drawn like the car seen from above
  const names = ["Front left", "Front right", "Rear left", "Rear right"];
  const temps = s.tyre_temp;
  const TYRE_COLD = tyreWindow.low, TYRE_HOT = tyreWindow.high + 5;
  const hot = temps.map((t, i) => [t, i]).filter(([t]) => t > TYRE_HOT).sort((x, y) => y[0] - x[0]);
  const cold = temps.map((t, i) => [t, i]).filter(([t]) => t < TYRE_COLD).sort((x, y) => x[0] - y[0]);
  let verdict, tone;
  if (hot.length) {
    verdict = `${names[hot[0][1]]} hot` + (cold.length ? `, ${names[cold[0][1]].toLowerCase()} cold` : "");
    tone = hot[0][0] > tyreWindow.high + 15 ? "bad" : "warn";
  }
  else if (cold.length === 4) { verdict = "All cold: push a little"; tone = "warn"; }
  else if (cold.length) { verdict = `${names[cold[0][1]]} cold`; tone = "warn"; }
  else { verdict = "All in the window"; tone = "good"; }
  out.push({ q: "Tyre status", tyres: temps, a: verdict, sub: "", tone });

  return out;
}

// ---------- screen ----------
let state = null;
function onState(s) { state = s; }

const esc = (t) => String(t).replace(/[&<>"]/g, (ch) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[ch]);

// Fuel left at the flag in laps (big) and in litres, then what to do.
function fuelCard(x) {
  const f = x.fuel;
  return `<section class="panel comp-card comp-fuel ${x.tone}"><span class="label">${esc(x.q)}</span>` +
    `<div class="fuel-nums"><span class="comp-answer num">${esc(f.laps)}</span><span class="fuel-laps num">${esc(f.litres)}</span></div>` +
    `<div class="fuel-tip"><b>${esc(f.tip)}</b><span class="comp-sub">${esc(f.perLap)}</span></div></section>`;
}

// Best lap in purple (real), theoretical best in cyan (possible).
function bestCard(x) {
  return `<section class="panel comp-card comp-best"><span class="label">${esc(x.q)}</span>` +
    `<div class="comp-answer num purple">${esc(x.best.lap)}</div>` +
    `<div class="fuel-tip"><span class="comp-sub">Theoretical</span><b class="num potential">${esc(x.best.theo)}</b></div></section>`;
}

// Pace verdict on top, then the last laps with their times (best in purple).
function paceCard(x) {
  const rows = x.history.map((l) =>
    `<li class="${l.best ? "best" : ""}"><span>Lap ${l.lap}</span><b class="num">${fmtLap(l.ms)}</b></li>`).join("");
  return `<section class="panel comp-card comp-pace ${x.tone}"><span class="label">${esc(x.q)}</span>` +
    `<div class="pace-head"><span class="comp-answer">${esc(x.a)}</span><span class="comp-sub">${esc(x.sub)}</span></div>` +
    `<ol class="pace-laps">${rows}</ol></section>`;
}

// Four tyre blocks laid out like the car seen from above, each colored by its temperature.
function tyreCard(x) {
  const tyre = (t, pos) => {
    const [r, g, b] = tyreColor(t);
    return `<div class="ct ${pos}" style="background:rgba(${r},${g},${b},0.28);border-color:rgb(${r},${g},${b})">` +
      `<span class="num" style="color:rgb(${r},${g},${b})">${Math.round(t)}°</span></div>`;
  };
  const [fl, fr, rl, rr] = x.tyres;
  return `<section class="panel comp-card comp-tyres ${x.tone}"><div class="label-row"><span class="label">${esc(x.q)}</span>` +
    `<span class="hint tyre-window" title="Which tyres are on the car? Click to change.">${esc(tyreWindowLabel())}</span></div>` +
    `<div class="car-tyres">${tyre(fl, "fl")}${tyre(fr, "fr")}${tyre(rl, "rl")}${tyre(rr, "rr")}</div></section>`;
}

function frame() {
  if (state) {
    const html = answers(state).map((x) => x.tyres ? tyreCard(x) : x.history ? paceCard(x) : x.fuel ? fuelCard(x) : x.best ? bestCard(x) :
      `<section class="panel comp-card ${x.tone}"><span class="label">${esc(x.q)}</span>` +
      `<div class="comp-answer">${esc(x.a)}</div><div class="comp-sub">${esc(x.sub)}</div></section>`).join("");
    setHtml("answers", html);
  }
  requestAnimationFrame(frame);
}

connect(onState);
requestAnimationFrame(frame);
