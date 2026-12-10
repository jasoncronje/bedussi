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
  main.innerHTML = `<div class="card"><b class="bad">Couldn't load.</b> <span class="muted">${esc(e.message)}</span></div>`;
}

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
  const tile = (k, v, sub, cls) => `<div class="tile"><div class="k">${k}</div><div class="v ${cls || ""}">${v}</div>${sub ? `<div class="s">${sub}</div>` : ""}</div>`;
  const gaps = (s.recentGaps || []).slice().reverse();
  main.innerHTML = `
    <div class="card hero">
      <span class="dot ${rec ? "good" : "bad"}"></span>
      <div>
        <div class="big">${rec ? "Recording" : "Not recording"}</div>
        <div class="muted small">Last record ${fmtAge(h.lastRecordAgeSeconds)} ago${h.problems && h.problems.length ? ` · <span class="bad">${esc(h.problems.join(", "))}</span>` : ""}</div>
      </div>
    </div>
    <div class="tiles">
      ${tile("Last record", fmtAge(h.lastRecordAgeSeconds), h.rawConnected ? "raw feed connected" : "raw feed disconnected", h.rawConnected ? "" : "bad")}
      ${tile("Events stream", evOk ? "OK" : "Stale", `last line ${fmtAge(h.eventsLineAgeSeconds)} ago`, evOk ? "good" : "bad")}
      ${tile("Last hour", `${s.rawMBLastHour} MB`, "raw, on disk")}
      ${tile("Today", s.rawMBPerHourToday == null ? "–" : `${s.rawMBPerHourToday} MB/h`, `${s.rawMBToday} MB since midnight`)}
      ${tile("Free disk", fmtBytes(h.freeBytes), `alert under ${fmtBytes(h.minFreeBytes)}`, h.freeBytes < h.minFreeBytes ? "bad" : "")}
      ${tile("Uptime", fmtAge(h.uptimeSeconds), s.revision ? `revision ${esc(s.revision)}` : "")}
    </div>
    <h2>Daily jobs</h2>
    <div class="card rows">
      <div><span>Hub archive</span><span class="r">${ha.lastError ? `<span class="bad">${esc(ha.lastError)}</span>` : "OK"}</span></div>
      <div><span class="muted">Last metrics day saved</span><span class="r num">${esc(s.lastMetricsDay || "none")}</span></div>
      <div><span class="muted">Sessions checked</span><span class="r">${ha.sessions ? fmtTime(ha.sessions * 1000, tz, true) : "not yet"}</span></div>
      <div><span>Eight Sleep pull</span><span class="r">${!es.enabled ? `<span class="muted">off (no login)</span>` : es.lastError ? `<span class="bad">${esc(es.lastError)}</span>` : "OK"}</span></div>
      <div><span class="muted">Last pull (since start)</span><span class="r num">${esc(es.lastPull || "not this run")}</span></div>
      <div><span class="muted">Newest Eight Sleep night</span><span class="r num">${esc(s.lastEightSleepDay || "none")}</span></div>
    </div>
    <h2>Recent gaps</h2>
    <div class="card">${gaps.length ? `<ul class="plain small">${gaps.map(g => `<li><span class="num">${fmtTime(g.ms, tz, true)}</span> · ${esc(g.text)}</li>`).join("")}</ul>` : `<span class="muted">None logged.</span>`}</div>
    ${h.lastError ? `<p class="note">Last stream error: ${esc(h.lastError)}</p>` : ""}
    <p class="note">Gaps since start: ${h.gapsSinceStart ?? "–"} · ${s.rawFiles} raw files, ${fmtBytes(s.rawBytesTotal)} · times in ${esc(tz)} · refreshes every 10 s</p>`;
}

// --- Nights -----------------------------------------------------------------------
function inBedText(n) {
  const sides = (n.inBed && n.inBed.sides) || {};
  const keys = Object.keys(sides);
  if (!keys.length) return `<span class="muted">–</span>`;
  return keys.map(k => {
    const e = sides[k];
    const label = keys.length > 1 || k !== "bed" ? `<span class="muted">${k[0].toUpperCase()}</span> ` : "";
    return `${label}${fmtDur(e.inBedMs)} · ${e.exits} exit${e.exits === 1 ? "" : "s"}`;
  }).join("<br>");
}
function filesList(files) {
  const raw = files.filter(f => f.kind === "raw"), st = files.filter(f => f.kind === "state");
  const li = f => `<a href="${esc(f.url)}" download>${esc(f.name)} <span class="muted">${fmtBytes(f.bytes)}</span></a>`;
  return `<details><summary>${raw.length} raw, ${st.length} state</summary><div class="files">${raw.map(li).join("")}${st.map(li).join("")}</div></details>`;
}

async function showNights() {
  let d;
  try { d = await getJSON("/api/nights"); } catch (e) { return fail(e); }
  const rows = d.nights.map(n => `
    <tr>
      <td><a href="#/night/${n.night}"><b>${fmtNight(n.night)}</b></a>${n.pending ? `<div class="muted small">summary being built</div>` : ""}</td>
      <td>${n.pending ? "" : inBedText(n)}${n.inBed && n.inBed.source === "state" ? `<div class="muted small">from presence states</div>` : ""}</td>
      <td class="n">${n.pending ? "" : pct(n.coverage.ratio)}<div class="muted small">${n.pending ? "" : `${n.gapCount} gap${n.gapCount === 1 ? "" : "s"}`}</div></td>
      <td class="n hide-sm">${fmtBytes(n.rawBytes)}<div class="muted small">state ${fmtBytes(n.stateBytes)}</div></td>
      <td class="hide-sm small">${filesList(n.files || [])}</td>
    </tr>`).join("");
  main.innerHTML = `
    <h1>Nights</h1>
    ${d.nights.length ? `<table class="nights">
      <thead><tr><th>Night</th><th>In bed</th><th class="n">Raw coverage</th><th class="n hide-sm">Size</th><th class="hide-sm">Files</th></tr></thead>
      <tbody>${rows}</tbody></table>` : `<div class="card muted">No nights recorded yet.</div>`}
    <p class="note">A night runs from the evening's date, 18:00 to 12:00 (${esc(d.timeZone)}). Coverage: minutes with raw records.</p>`;
  if (d.nights.some(n => n.pending)) setTimeout(() => { if (location.hash === "#/nights") showNights(); }, 15000);
}

// --- Night detail -----------------------------------------------------------------
async function showNight(day) {
  main.innerHTML = `<p class="muted">Loading ${fmtNight(day)}… (the first time can take a few seconds)</p>`;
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
  const stat = (k, v, sub) => `<div class="tile"><div class="k">${k}</div><div class="v">${v}</div>${sub ? `<div class="s">${sub}</div>` : ""}</div>`;
  const bedStats = Object.keys(sides).map(k => stat(`In bed · ${k}`, fmtDur(sides[k].inBedMs),
    `${fmtTime(sides[k].inMs, tz)}–${fmtTime(sides[k].outMs, tz)} · ${sides[k].exits} exit${sides[k].exits === 1 ? "" : "s"}`)).join("");
  main.innerHTML = `
    <a class="back small" href="#/nights">← Nights</a>
    <h1>${fmtNight(n.night)} <span class="muted small">night</span></h1>
    <div class="stats">
      ${bedStats || stat("In bed", "–", "no presence data")}
      ${stat("Raw coverage", pct(n.coverage.ratio), `${n.coverage.gaps.length} gap${n.coverage.gaps.length === 1 ? "" : "s"} · ${n.records.toLocaleString()} records`)}
      ${stat("Size", fmtBytes(n.rawBytes), `state ${fmtBytes(n.stateBytes)}`)}
      ${es.map(e => stat(`Eight Sleep${e.side ? " · " + e.side : ""}`, e.score ?? "–", e.sleepSeconds ? `score · slept ${fmtDur(e.sleepSeconds * 1000)}` : "score")).join("")}
    </div>
    ${notes.map(t => `<p class="note">${esc(t)}</p>`).join("")}
    <div id="charts"></div>
    <h2>Marks</h2>
    <div class="card">${n.markers.length ? `<ul class="plain small">${n.markers.map(m => `<li><span class="num">${fmtTime(m[0], tz)}</span> · ${esc(m[1])}</li>`).join("")}</ul>` : `<span class="muted">None.</span>`}</div>
    <h2>Gaps</h2>
    <div class="card small">
      ${n.coverage.gaps.length ? `<ul class="plain">${n.coverage.gaps.map(g => `<li class="num">${fmtTime(g[0], tz)}–${fmtTime(g[1], tz)} <span class="muted">(${fmtDur(g[1] - g[0])} without raw records)</span></li>`).join("")}</ul>` : `<span class="muted">No minute without raw records.</span>`}
      ${n.gapsLog.length ? `<p class="muted">gaps.log:</p><ul class="plain">${n.gapsLog.map(g => `<li><span class="num">${fmtTime(g.ms, tz)}</span> · ${esc(g.text)}</li>`).join("")}</ul>` : ""}
    </div>
    <h2>Files</h2>
    <div class="card small">${filesList(n.files)} <p class="muted">Summary: <a href="/api/night/${n.night}" download="${n.night}.json">${n.night}.json</a> · built ${fmtTime(n.builtMs, tz, true)}</p></div>`;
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
          for (const [side, e] of Object.entries(n.inBed.sides || {})) {
            ctx.fillStyle = css(side === "right" ? "--band-right" : "--band-left");
            for (const [a, b] of e.stretches || []) {
              const x0 = u.valToPos(a / 1000, "x", true), x1 = u.valToPos(b / 1000, "x", true);
              ctx.fillRect(x0, top, Math.max(1, x1 - x0), h);
            }
          }
        }
        ctx.strokeStyle = css("--mark");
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
  const L = css("--left"), L2 = css("--left2"), R = css("--right"), R2 = css("--right2"), ES = css("--es"), ROOM = css("--room");
  const line = (label, key, stroke, extra) => ({label, key, stroke, width: 1.5, ...extra});
  const dash = {dash: [6, 4]};
  const esPts = {width: 1.5, dash: [4, 3], spanGaps: true, points: {show: true, size: 4}};
  const defs = [
    {title: "Presence (capacitance)", bands: true, unit: "", series: [
      line("Left center", "left.presenceCenter", L), line("Left inner", "left.presenceInner", L2),
      line("Right center", "right.presenceCenter", R), line("Right inner", "right.presenceInner", R2)]},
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
  const width = () => Math.max(280, box.clientWidth - 12);
  const height = innerWidth < 640 ? 170 : 210;
  const axis = {stroke: css("--muted"), grid: {stroke: css("--grid"), width: 1}, ticks: {stroke: css("--grid"), width: 1}};
  for (const def of defs) {
    const present = def.series.filter(x => (s[x.key] || []).some(v => v != null));
    const el = document.createElement("div");
    el.className = "chart";
    el.innerHTML = `<h3>${esc(def.title)}</h3>`;
    box.appendChild(el);
    if (!present.length) {
      el.insertAdjacentHTML("beforeend", `<div class="empty">No data for this night.</div>`);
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
        charts.forEach(c => c.setSize({width: Math.max(280, b.clientWidth - 12), height: innerWidth < 640 ? 170 : 210}));
      }, 150);
    });
  }
}
