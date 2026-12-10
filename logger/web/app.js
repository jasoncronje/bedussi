// Bedussi logger dashboard: read-only. Three views by URL hash:
// #/status, #/nights, #/night/<YYYY-MM-DD>. Data from /api/*; charts with uPlot.
"use strict";

const main = document.getElementById("main");
let timer = null;      // status refresh
let charts = [];       // uPlot instances on screen
let lastNight = null;  // the night summary on screen, to redraw on theme change

function esc(s) {
  return String(s ?? "").replace(/[&<>"']/g, c => ({"&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;"}[c]));
}
async function getJSON(url) {
  const r = await fetch(url, {cache: "no-store"});
  if (!r.ok) throw new Error(`${url}: ${r.status}`);
  return r.json();
}
function css(name) { return getComputedStyle(document.documentElement).getPropertyValue(name).trim(); }

// --- Formatting -------------------------------------------------------------------
function fmtDur(ms) {
  if (ms == null) return "–";
  const m = Math.round(ms / 60000);
  return m >= 60 ? `${Math.floor(m / 60)} h ${String(m % 60).padStart(2, "0")} m` : `${m} m`;
}
function fmtAge(s) {
  if (s == null) return "never";
  if (s < 90) return `${Math.round(s)} s`;
  if (s < 5400) return `${Math.round(s / 60)} min`;
  if (s < 172800) return `${(s / 3600).toFixed(1)} h`;
  return `${Math.round(s / 86400)} days`;
}
function fmtBytes(b) {
  if (b == null) return "–";
  if (b >= 1e12) return `${(b / 1e12).toFixed(2)} TB`;
  if (b >= 1e9) return `${(b / 1e9).toFixed(1)} GB`;
  if (b >= 1e6) return `${(b / 1e6).toFixed(1)} MB`;
  return `${Math.round(b / 1e3)} kB`;
}
function fmtTime(ms, tz, withDay) {
  if (ms == null) return "–";
  const o = {hour: "2-digit", minute: "2-digit", hourCycle: "h23", timeZone: tz};
  if (withDay) Object.assign(o, {weekday: "short", day: "numeric", month: "short"});
  return new Intl.DateTimeFormat(undefined, o).format(new Date(ms));
}
function fmtNight(day) {
  const [y, m, d] = day.split("-").map(Number);
  return new Intl.DateTimeFormat(undefined, {weekday: "short", day: "numeric", month: "short", timeZone: "UTC"})
    .format(new Date(Date.UTC(y, m - 1, d)));
}
function pct(r) { return r == null ? "–" : `${(r * 100).toFixed(r >= 0.999 && r < 1 ? 2 : 1)} %`; }

// --- Router -----------------------------------------------------------------------
function route() {
  clearInterval(timer);
  timer = null;
  destroyCharts();
  lastNight = null;
  const h = location.hash || "#/status";
  const m = h.match(/^#\/night\/(\d{4}-\d{2}-\d{2})$/);
  const tab = m ? "nights" : h.startsWith("#/nights") ? "nights" : "status";
  document.querySelectorAll(".top nav a").forEach(a => a.classList.toggle("on", a.dataset.tab === tab));
  if (m) return showNight(m[1]);
  if (tab === "nights") return showNights();
  showStatus();
  timer = setInterval(showStatus, 10000);
}
window.addEventListener("hashchange", route);
window.addEventListener("DOMContentLoaded", route);
window.matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => {
  if (lastNight) drawCharts(lastNight);
});

function fail(e) {
  main.innerHTML = `<h1>Couldn't load</h1><p class="lede"><span class="bad">${esc(e.message)}</span></p>`;
}
function plural(n, w) { return `${n} ${w}${n === 1 ? "" : "s"}`; }
const fig = (k, v, sub, cls) =>
  `<div class="fig"><div class="k">${k}</div><div class="v ${cls || ""}">${v}</div>${sub ? `<div class="s">${sub}</div>` : ""}</div>`;
const row = (k, v, sub) => `<div${sub ? ` class="sub"` : ""}><dt>${k}</dt><dd>${v}</dd></div>`;
const events = (items, short) => items.length
  ? `<ul class="events${short ? " short" : ""}">${items.map(([t, x]) => `<li><time>${t}</time><span>${x}</span></li>`).join("")}</ul>`
  : "";

// --- Status -----------------------------------------------------------------------
async function showStatus() {
  let s;
  try { s = await getJSON("/api/status"); } catch (e) { return fail(e); }
  if (!location.hash.startsWith("#/status") && location.hash) return;
  const h = s.health || {};
  const tz = s.timeZone;
  const rec = s.recording;
  const evOk = h.eventsConnected && h.eventsLineAgeSeconds != null && h.eventsLineAgeSeconds <= h.staleAfterSeconds;
  const ha = h.hubArchive || {}, es = h.eightSleep || {};
  const gaps = (s.recentGaps || []).slice().reverse();
  const problems = h.problems && h.problems.length ? ` <span class="bad">${esc(h.problems.join(", "))}</span>.` : "";
  main.innerHTML = `
    <div class="state"><span class="dot ${rec ? "good" : "bad"}" aria-hidden="true"></span><h1>${rec ? "Recording" : "Not recording"}</h1></div>
    <p class="lede">Last record ${fmtAge(h.lastRecordAgeSeconds)} ago.${problems}</p>
    <div class="figs">
      ${fig("Last record", fmtAge(h.lastRecordAgeSeconds), h.rawConnected ? "Raw feed connected" : "Raw feed disconnected", h.rawConnected ? "" : "bad")}
      ${fig("Events stream", evOk ? "OK" : "Stale", `Last line ${fmtAge(h.eventsLineAgeSeconds)} ago`, evOk ? "" : "bad")}
      ${fig("Last hour", `${s.rawMBLastHour} MB`, "Raw, on disk")}
      ${fig("Today", s.rawMBPerHourToday == null ? "–" : `${s.rawMBPerHourToday} MB/h`, `${s.rawMBToday} MB since midnight`)}
      ${fig("Free disk", fmtBytes(h.freeBytes), `Alert under ${fmtBytes(h.minFreeBytes)}`, h.freeBytes < h.minFreeBytes ? "bad" : "")}
      ${fig("Uptime", fmtAge(h.uptimeSeconds), s.revision ? `Revision ${esc(s.revision)}` : "")}
    </div>
    <section>
      <h2>Daily jobs</h2>
      <dl class="rows">
        ${row("Hub archive", ha.lastError ? `<span class="bad">${esc(ha.lastError)}</span>` : "OK")}
        ${row("Last metrics day saved", esc(s.lastMetricsDay || "None"), true)}
        ${row("Sessions checked", ha.sessions ? fmtTime(ha.sessions * 1000, tz, true) : "Not yet", true)}
        ${row("Eight Sleep pull", !es.enabled ? `<span class="muted">Off (no login)</span>` : es.lastError ? `<span class="bad">${esc(es.lastError)}</span>` : "OK")}
        ${row("Last pull since start", esc(es.lastPull || "Not this run"), true)}
        ${row("Newest Eight Sleep night", esc(s.lastEightSleepDay || "None"), true)}
      </dl>
    </section>
    <section>
      <h2>Recent gaps</h2>
      ${events(gaps.map(g => [fmtTime(g.ms, tz, true), esc(g.text)])) || `<p class="empty">None logged.</p>`}
      ${h.lastError ? `<p class="note">Last stream error: ${esc(h.lastError)}</p>` : ""}
      <p class="note">${h.gapsSinceStart ?? "–"} gaps since start · ${s.rawFiles} raw files, ${fmtBytes(s.rawBytesTotal)} · times in ${esc(tz)} · refreshes every 10 s</p>
    </section>`;
}

// --- Nights -----------------------------------------------------------------------
function inBedText(n) {
  const sides = (n.inBed && n.inBed.sides) || {};
  const keys = Object.keys(sides);
  if (!keys.length) return `<span class="muted">–</span>`;
  return keys.map(k => {
    const e = sides[k];
    const label = keys.length > 1 || k !== "bed" ? `<span class="muted">${k[0].toUpperCase() + k.slice(1)}</span> ` : "";
    return `<div>${label}${fmtDur(e.inBedMs)}<span class="s">${plural(e.exits, "exit")}</span></div>`;
  }).join("");
}
function filesList(files) {
  const raw = files.filter(f => f.kind === "raw"), st = files.filter(f => f.kind === "state");
  const li = f => `<a href="${esc(f.url)}" download><span>${esc(f.name)}</span><span class="muted">${fmtBytes(f.bytes)}</span></a>`;
  return `<details><summary>${raw.length} raw, ${st.length} state</summary><div class="files">${raw.map(li).join("")}${st.map(li).join("")}</div></details>`;
}

async function showNights() {
  let d;
  try { d = await getJSON("/api/nights"); } catch (e) { return fail(e); }
  const rows = d.nights.map(n => `
    <tr data-href="#/night/${n.night}">
      <td class="night"><a href="#/night/${n.night}">${fmtNight(n.night)}</a>${n.pending ? `<span class="s">Summary being built</span>` : ""}</td>
      <td>${n.pending ? "" : inBedText(n)}${n.inBed && n.inBed.source === "state" ? `<span class="s">From presence states</span>` : ""}</td>
      <td class="n">${n.pending ? "" : `${pct(n.coverage.ratio)}<span class="s">${plural(n.gapCount, "gap")}</span>`}</td>
      <td class="n hide-sm">${fmtBytes(n.rawBytes)}<span class="s">State ${fmtBytes(n.stateBytes)}</span></td>
      <td class="hide-sm">${filesList(n.files || [])}</td>
    </tr>`).join("");
  main.innerHTML = `
    <h1>Nights</h1>
    <p class="lede">A night runs from the evening's date, 18:00 to 12:00 (${esc(d.timeZone)}). Coverage counts minutes with raw records.</p>
    <section>
    ${d.nights.length ? `<div class="table-wrap"><table class="nights">
      <thead><tr><th>Night</th><th>In bed</th><th class="n">Raw coverage</th><th class="n hide-sm">Size</th><th class="hide-sm">Files</th></tr></thead>
      <tbody>${rows}</tbody></table></div>` : `<p class="empty">No nights recorded yet.</p>`}
    </section>`;
  main.querySelectorAll("tr[data-href]").forEach(tr => tr.addEventListener("click", e => {
    if (!e.target.closest("a, details")) location.hash = tr.dataset.href;
  }));
  if (d.nights.some(n => n.pending)) setTimeout(() => { if (location.hash === "#/nights") showNights(); }, 15000);
}

// --- Night detail -----------------------------------------------------------------
async function showNight(day) {
  main.innerHTML = `<p class="loading">Loading ${fmtNight(day)}. The first time can take a few seconds.</p>`;
  let n;
  try { n = await getJSON(`/api/night/${day}`); } catch (e) { return fail(e); }
  if (location.hash !== `#/night/${day}`) return;
  const tz = n.timeZone;
  const sides = n.inBed.sides || {};
  const src = n.sources;
  const notes = [];
  if (!src.state) notes.push("No state files: presence, temperatures and levels are empty.");
  if (!src.metrics) notes.push("No hub vitals for this night.");
  else if (src.metrics === "hub") notes.push("Hub vitals are live from the hub (not archived yet).");
  if (!src.eightSleep) notes.push("No Eight Sleep figures for this night (yet).");
  if (n.inBed.source === "state") notes.push("In-bed times come from the presence states (no archived hub session).");
  const es = n.eightSleep || [];
  const cap = k => k[0].toUpperCase() + k.slice(1);
  const bedFigs = Object.keys(sides).map(k => fig(k === "bed" ? "In bed" : `${cap(k)}, in bed`, fmtDur(sides[k].inBedMs),
    `${fmtTime(sides[k].inMs, tz)}–${fmtTime(sides[k].outMs, tz)} · ${plural(sides[k].exits, "exit")}`)).join("");
  const gaps = n.coverage.gaps;
  main.innerHTML = `
    <a class="back" href="#/nights">← Nights</a>
    <h1>${fmtNight(n.night)}</h1>
    <div class="figs">
      ${bedFigs || fig("In bed", "–", "No presence data")}
      ${fig("Raw coverage", pct(n.coverage.ratio), `${plural(gaps.length, "gap")} · ${n.records.toLocaleString()} records`)}
      ${fig("Size", fmtBytes(n.rawBytes), `State ${fmtBytes(n.stateBytes)}`)}
      ${es.map(e => fig(`Eight Sleep${e.side ? ", " + e.side : ""}`, e.score ?? "–", e.sleepSeconds ? `Score · slept ${fmtDur(e.sleepSeconds * 1000)}` : "Score")).join("")}
    </div>
    ${notes.length ? `<p class="note">${notes.map(esc).join(" ")}</p>` : ""}
    <section>
      <h2>Through the night</h2>
      <p class="note">Left side in full ink, right side lighter, Eight Sleep dashed with points. Dashed verticals are marks; shading is time in bed. Drag across a chart to zoom, double-click to reset.</p>
      <div id="charts" class="charts"></div>
    </section>
    <section>
      <h2>Marks</h2>
      ${events(n.markers.map(m => [fmtTime(m[0], tz), esc(m[1])]), true) || `<p class="empty">None.</p>`}
    </section>
    <section>
      <h2>Gaps</h2>
      ${events(gaps.map(g => [`${fmtTime(g[0], tz)}–${fmtTime(g[1], tz)}`, `${fmtDur(g[1] - g[0])} without raw records`])) || `<p class="empty">No minute without raw records.</p>`}
      ${n.gapsLog.length ? `<h3 class="sub-h">gaps.log</h3>${events(n.gapsLog.map(g => [fmtTime(g.ms, tz), esc(g.text)]), true)}` : ""}
    </section>
    <section>
      <h2>Files</h2>
      ${filesList(n.files)}
      <p class="note">Summary <a href="/api/night/${n.night}" download="${n.night}.json">${n.night}.json</a>, built ${fmtTime(n.builtMs, tz, true)}.</p>
    </section>`;
  lastNight = n;
  drawCharts(n);
}

function destroyCharts() {
  charts.forEach(c => c.destroy());
  charts = [];
}

// Draws in-bed bands (presence chart) and marks (every chart) under the series.
function overlay(n, bands) {
  return {
    hooks: {
      drawClear: [u => {
        const ctx = u.ctx, top = u.bbox.top, h = u.bbox.height;
        ctx.save();
        if (bands) {
          // Faint shading for time in bed, plus a 3px rule per side along the top
          // (left in full ink, right lighter) so the two sides stay apart.
          const strip = 3 * devicePixelRatio;
          Object.entries(n.inBed.sides || {}).forEach(([side, e], i) => {
            for (const [a, b] of e.stretches || []) {
              const x0 = u.valToPos(a / 1000, "x", true), x1 = u.valToPos(b / 1000, "x", true);
              const w = Math.max(1, x1 - x0);
              ctx.fillStyle = css("--c-band");
              ctx.fillRect(x0, top, w, h);
              ctx.fillStyle = css(side === "right" ? "--c-band2" : "--c-a");
              ctx.fillRect(x0, top + i * (strip + devicePixelRatio), w, strip);
            }
          });
        }
        ctx.strokeStyle = css("--c-mark");
        ctx.setLineDash([3 * devicePixelRatio, 3 * devicePixelRatio]);
        ctx.lineWidth = devicePixelRatio;
        for (const [ms] of n.markers) {
          const x = Math.round(u.valToPos(ms / 1000, "x", true));
          ctx.beginPath(); ctx.moveTo(x, top); ctx.lineTo(x, top + h); ctx.stroke();
        }
        ctx.restore();
      }],
    },
  };
}

function drawCharts(n) {
  destroyCharts();
  const box = document.getElementById("charts");
  if (!box) return;
  box.innerHTML = "";
  const s = n.series, tz = n.timeZone;
  // Sides are told apart by ink weight, not hue: the brand keeps blue and
  // orange for temperature. Eight Sleep, the outside reference, is dashed.
  const L = css("--c-a"), R = css("--c-b"), ES = css("--c-ref"), ROOM = css("--c-room");
  const line = (label, key, stroke, extra) => ({label, key, stroke, width: 1.5, ...extra});
  const dash = {dash: [5, 4]};
  const esPts = {width: 1.25, dash: [2, 3], spanGaps: true, points: {show: true, size: 4, fill: ES}};
  const defs = [
    {title: "Presence (capacitance)", bands: true, unit: "", series: [
      line("Left center", "left.presenceCenter", L), line("Left inner", "left.presenceInner", L, dash),
      line("Right center", "right.presenceCenter", R), line("Right inner", "right.presenceInner", R, dash)]},
    {title: "Bed surface (°C)", unit: "°", series: [
      line("Left", "left.bedC", L), line("Right", "right.bedC", R), line("Room", "roomC", ROOM, {width: 1})]},
    {title: "Heating level", unit: "", series: [
      line("Left target", "left.targetLevel", L, dash), line("Left current", "left.currentLevel", L),
      line("Right target", "right.targetLevel", R, dash), line("Right current", "right.currentLevel", R)]},
    {title: "Water (°C)", unit: "°", series: [line("Left", "left.waterC", L), line("Right", "right.waterC", R)]},
    {title: "Heart rate (bpm)", unit: "", series: [
      line("Hub left", "left.hr", L), line("Hub right", "right.hr", R), line("Eight Sleep", "es.hr", ES, esPts)]},
    {title: "Breathing (per min)", unit: "", series: [
      line("Hub left", "left.br", L), line("Hub right", "right.br", R), line("Eight Sleep", "es.br", ES, esPts)]},
    {title: "HRV, RMSSD (ms)", unit: "", series: [
      line("Hub left", "left.hrv", L), line("Hub right", "right.hrv", R), line("Eight Sleep", "es.hrv", ES, esPts)]},
  ];
  const sync = uPlot.sync("night");
  const width = () => Math.max(280, box.clientWidth);
  const height = innerWidth < 640 ? 180 : 220;
  const font = `12px ${getComputedStyle(document.body).fontFamily}`;
  const axis = {stroke: css("--c-axis"), font, grid: {stroke: css("--c-grid"), width: 1}, ticks: {show: false}};
  for (const def of defs) {
    const present = def.series.filter(x => (s[x.key] || []).some(v => v != null));
    const el = document.createElement("div");
    el.className = "chart";
    el.innerHTML = `<h3>${esc(def.title)}</h3>`;
    box.appendChild(el);
    if (!present.length) {
      el.insertAdjacentHTML("beforeend", `<p class="empty">No data for this night.</p>`);
      continue;
    }
    const opts = {
      width: width(), height,
      tzDate: ts => uPlot.tzDate(new Date(ts * 1e3), tz),
      cursor: {sync: {key: sync.key}, drag: {x: true, y: false}},
      scales: {x: {time: true, min: n.window.fromMs / 1000, max: n.window.toMs / 1000}},
      axes: [{...axis}, {...axis, size: 44, values: (u, vals) => vals.map(v => v + def.unit)}],
      series: [{label: "Time", value: (u, v) => v == null ? "–" : fmtTime(v * 1000, tz)},
        ...present.map(x => ({...x, value: (u, v) => v == null ? "–" : (Math.round(v * 10) / 10) + def.unit}))],
      plugins: [overlay(n, def.bands)],
      legend: {live: true},
    };
    const data = [s.x, ...present.map(x => s[x.key])];
    const u = new uPlot(opts, data, el);
    charts.push(u);
  }
  if (!drawCharts.resizer) {
    drawCharts.resizer = true;
    let t;
    window.addEventListener("resize", () => {
      clearTimeout(t);
      t = setTimeout(() => {
        const b = document.getElementById("charts");
        if (!b) return;
        charts.forEach(c => c.setSize({width: Math.max(280, b.clientWidth), height: innerWidth < 640 ? 180 : 220}));
      }, 150);
    });
  }
}
