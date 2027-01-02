// Convertino Trim window (Video › Trim & crop and Audio › Trim).
//   Mark parts of the file on the timeline: they are kept (each its own file, or joined),
//   or cut out (the rest is joined). Crop works on every part of a video.
//   Every change asks Rust (trim.rs, trim_plan) what will be saved, and the side panel and the
//   Save button show exactly that; Save runs the same plan as a job (corner card, Undo).
//   The original is never changed.

import { resizeCrop, movingHandles } from "./crop-drag.js";

const tauri = window.__TAURI__;
const invoke = (cmd, args) => (tauri ? tauri.core.invoke(cmd, args) : demo(cmd, args));
const MEDIA = !tauri ? "" : /Windows/.test(navigator.userAgent) ? "http://cvmedia.localhost/" : "cvmedia://localhost/";
const $ = (id) => document.getElementById(id);
const isMac = /Mac/.test(navigator.platform || navigator.userAgent);
if (isMac) document.documentElement.dataset.os = "mac";
const bothKey = (e) => (isMac ? e.metaKey : e.ctrlKey);

const ICO = {
  play: '<svg viewBox="0 0 24 24"><path d="M8 5l11 7-11 7z" fill="currentColor" stroke="none"/></svg>',
  pause: '<svg viewBox="0 0 24 24"><path d="M8 5v14M16 5v14" stroke-width="3"/></svg>',
};
const MIN = 0.2; // shortest part the window makes

// ---------- state ----------

let info = null, D = 1, FPS = 30, isV = true, stem = "file";
let st = { mode: "keep", parts: [], sel: 0, join: false, fmt: "same", crop: { on: false, shape: "free", x: 0.25, y: 0, w: 0.5, h: 1 }, silChip: false };
let hist = [], fut = [], dirty = false, busy = false, plan = null, planErr = "", planGen = 0;
let playing = false, preview = false, loop = false, raf = 0, zoom = 1, peaks = [];
let media = null;
const tl = $("tl"), layer = $("layer"), ph = $("ph"), wave = $("wave"), cbox = $("cbox");

const fmt = (t) => {
  t = Math.max(0, t);
  const tenths = Math.round(t * 10), h = Math.floor(tenths / 36000), m = Math.floor(tenths / 600) % 60, s = (tenths % 600) / 10;
  const ss = (s < 10 ? "0" : "") + s.toFixed(1);
  return h ? `${h}:${String(m).padStart(2, "0")}:${ss}` : `${m}:${ss}`;
};
const len = (t) => t.toFixed(1) + " s";
const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
const frame = () => 1 / FPS;
const snap = (t) => Math.round(t * FPS) / FPS;

function snapshot() { return JSON.stringify(st); }
function record() {
  hist.push(snapshot());
  if (hist.length > 100) hist.shift();
  fut = [];
  setDirty(true);
}
function setDirty(v) {
  dirty = v;
  document.title = `${v ? "• " : ""}${info ? `${info.name} – ` : ""}${isV ? "Trim & crop" : "Trim"}`;
}
function undo() { if (hist.length) { fut.push(snapshot()); st = JSON.parse(hist.pop()); setDirty(true); draw(); } }
function redo() { if (fut.length) { hist.push(snapshot()); st = JSON.parse(fut.pop()); setDirty(true); draw(); } }

const sorted = () => st.parts.map((p, i) => ({ ...p, i })).sort((x, y) => x.a - y.a);
/** What plays in "Preview result": the kept spans, as the plan says (or worked out the same way while it loads). */
function keptSpans() {
  if (plan && plan.keptParts) return plan.keptParts;
  const ps = sorted();
  if (st.mode === "keep") return ps.map((p) => [p.a, p.b]);
  const k = []; let t = 0;
  for (const p of ps) { if (p.a > t + 0.1) k.push([t, p.a]); t = Math.max(t, p.b); }
  if (D > t + 0.1) k.push([t, D]);
  return k;
}
const tAt = (x) => Math.min(D, Math.max(0, ((x - tl.getBoundingClientRect().left) / tl.clientWidth) * D));
function neighbours(i) {
  const ps = sorted(), k = ps.findIndex((p) => p.i === i);
  return [k > 0 ? ps[k - 1].b : 0, k < ps.length - 1 ? ps[k + 1].a : D];
}

// ---------- drawing ----------

function drawWave() {
  const dpr = devicePixelRatio || 1, w = wave.clientWidth, h = wave.clientHeight;
  if (!w || !h) return;
  wave.width = Math.round(w * dpr); wave.height = Math.round(h * dpr);
  const c = wave.getContext("2d");
  c.setTransform(dpr, 0, 0, dpr, 0, 0);
  c.clearRect(0, 0, w, h);
  if (!peaks.length) return;
  c.fillStyle = getComputedStyle($("ruler")).color;
  const n = peaks.length, bw = w / n;
  for (let i = 0; i < n; i++) {
    const v = Math.max(0.01, peaks[i]) * (h / 2 - 2);
    c.fillRect(i * bw, h / 2 - v, Math.max(1, bw - 0.3), v * 2);
  }
}
function ruler() {
  const w = tl.clientWidth || 1, per = w / D;
  const steps = [0.5, 1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600];
  const step = steps.find((s) => s * per >= 56) || 3600;
  let h = "";
  const label = (t) => (D >= 60 ? fmt(t).replace(/\.\d$/, "") : (Math.round(t * 10) / 10) + "s");
  for (let t = 0; t <= D - step * 0.35; t += step) h += `<span class="${t === 0 ? "first" : ""}" style="left:${(t / D) * 100}%">${label(t)}</span>`;
  h += `<span class="last" style="left:100%">${label(D)}</span>`;
  $("ruler").innerHTML = h;
}

function draw() {
  tl.classList.toggle("cutmode", st.mode === "cut");
  $("plist").classList.toggle("cutmode-list", st.mode === "cut");
  document.querySelectorAll("[data-mode]").forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.mode === st.mode)));
  const ps = sorted();
  let h = "";
  if (st.mode === "keep") {
    let t = 0;
    for (const p of ps) { if (p.a > t) h += `<div class="dim" style="left:${(t / D) * 100}%;width:${((p.a - t) / D) * 100}%"></div>`; t = p.b; }
    if (t < D) h += `<div class="dim" style="left:${(t / D) * 100}%;width:${((D - t) / D) * 100}%"></div>`;
  }
  ps.forEach((p, k) => {
    h += `<div class="part${p.i === st.sel ? " sel" : ""}" data-i="${p.i}" style="left:${(p.a / D) * 100}%;width:${((p.b - p.a) / D) * 100}%"><span class="tag">${st.mode === "cut" ? "Cut " : ""}${k + 1}</span><span class="ha" data-e="a"></span><span class="hb" data-e="b"></span></div>`;
  });
  layer.innerHTML = h;
  $("ptitle").textContent = st.mode === "keep" ? "Parts to keep" : "Parts to cut out";
  const separate = st.mode === "keep" && ps.length > 1 && !st.join;
  const names = plan && separate ? plan.outputs.map((o) => o.stem) : [];
  $("plist").innerHTML = ps
    .map((p, k) => {
      const removable = st.parts.length > 1;
      const field = separate ? `<span></span><input value="${esc(p.name)}" placeholder="${esc(names[k] || `${stem} - ${k + 1}`)}" data-name="${p.i}" aria-label="File name of part ${k + 1}">` : "";
      return `<div class="prow${p.i === st.sel ? " sel" : ""}" data-i="${p.i}"><span class="n">${k + 1}</span><span class="tr">${fmt(p.a)} – ${fmt(p.b)}</span><button class="x" type="button" data-del="${p.i}" title="Remove part (Del)" aria-label="Remove part ${k + 1}" ${removable ? "" : "disabled"}>✕</button><span></span><span class="ln">${len(p.b - p.a)}${st.mode === "cut" ? " cut out" : ""}</span>${field}</div>`;
    })
    .join("");
  const multi = st.mode === "keep" && ps.length > 1;
  $("join").hidden = $("join-l").hidden = !multi;
  $("join").value = st.join ? "join" : "sep";
  $("fmt").value = st.fmt;
  $("chip").hidden = !st.silChip;
  $("undo").disabled = !hist.length; $("redo").disabled = !fut.length;
  if (isV) {
    $("crop").setAttribute("aria-pressed", String(st.crop.on));
    $("shape").hidden = !st.crop.on;
    $("shape").value = st.crop.shape;
    cbox.hidden = $("cfields").hidden = !st.crop.on;
    placeCrop();
  }
  tick();
  askPlan();
}

// ---------- the plan (what Save will make), from Rust ----------

function request() {
  return {
    mode: st.mode,
    parts: st.parts.map((p) => ({ a: +p.a.toFixed(3), b: +p.b.toFixed(3), name: p.name || "" })),
    join: st.join,
    format: st.fmt,
    crop: isV && st.crop.on ? [st.crop.x, st.crop.y, st.crop.w, st.crop.h] : null,
    name: "",
  };
}
let planTimer = 0;
function askPlan() {
  clearTimeout(planTimer);
  const gen = ++planGen;
  $("save").disabled = true; // until the plan for this state is back
  planTimer = setTimeout(async () => {
    try {
      const p = await invoke("trim_plan", { ask: request() });
      if (gen !== planGen) return;
      plan = p; planErr = "";
    } catch (e) {
      if (gen !== planGen) return;
      plan = null; planErr = String(e && e.message ? e.message : e);
    }
    summary();
    tick(); // "left out" on the picture follows the plan's parts
    // The placeholders on the part names come from the plan.
    const separate = st.mode === "keep" && st.parts.length > 1 && !st.join;
    if (plan && separate) document.querySelectorAll("[data-name]").forEach((inp, k) => { if (plan.outputs[k]) inp.placeholder = plan.outputs[k].stem; });
  }, 60);
}

function summary() {
  const box = $("outbox"), save = $("save");
  if (!plan) {
    box.innerHTML = `<p class="warn">${esc(planErr || "…")}</p>`;
    save.disabled = true; save.textContent = "Save";
    return;
  }
  const files = plan.outputs, n = files.length, joined = plan.keptParts.length > 1 && n === 1;
  save.textContent = n > 1 ? `Save ${n} files` : "Save";
  save.disabled = busy || plan.unchanged;
  save.title = plan.unchanged ? "This is still the whole file: move an edge, add a part or crop first" : "";
  const segs = plan.keptParts.map(([a, b]) => `<i style="left:${(a / D) * 100}%;width:${((b - a) / D) * 100}%"></i>`).join("");
  const removed = st.mode === "cut" ? ` · ${len(plan.removed)} cut out` : "";
  box.innerHTML =
    `<div class="big">${len(plan.kept)} <small>of ${len(D)} kept${removed}</small></div><div class="bar">${segs}</div>` +
    (plan.unchanged
      ? `<p>Nothing to save yet: this is the whole ${isV ? "video" : "recording"}. Move an edge, add a part${isV ? ", or turn on Crop" : ""}.</p>`
      : `<div class="lbl">Saves ${n > 1 ? n + " files" : "1 file"} next to the original:</div>` +
        `<ul>${files.map((o) => `<li><span>${esc(o.stem)}.${esc(o.ext)}</span><span>${len(o.seconds)}</span></li>`).join("")}</ul>` +
        (plan.crop ? `<p>Crop: ${plan.crop.w} × ${plan.crop.h}, on every part.</p>` : "") +
        (joined ? `<p>${plan.keptParts.length} pieces joined into one file.</p>` : "") +
        `<p>${esc(plan.how).replace(/^(.+?[.:])(?=\s)/, "<b>$1</b>")}</p>`) +
    `<p class="muted">${esc(info.name)} stays as it is.</p>`;
}

// ---------- crop ----------

const RATIO = { orig: () => info.media.width / info.media.height, "0.5625": () => 9 / 16, 1: () => 1, "0.8": () => 0.8, "1.7778": () => 16 / 9 };
const frameAspect = () => info.media.width / Math.max(1, info.media.height);
const even = (v) => Math.floor(v / 2) * 2;
/** The crop that gets saved: whole, even pixels, as trim.rs (even_crop) makes it. */
function cropPx() {
  const c = st.crop, { width: W, height: H } = info.media;
  const [x, y, w, h] = [c.x * W, c.y * H, c.w * W, c.h * H].map(Math.round);
  if (x === 0 && y === 0 && w >= W && h >= H) return { x, y, w: W, h: H };
  return { x: even(x), y: even(y), w: even(Math.min(w, W - even(x))), h: even(Math.min(h, H - even(y))) };
}
function setCropPx({ x, y, w, h }) {
  const { width: W, height: H } = info.media;
  Object.assign(st.crop, { x: x / W, y: y / H, w: w / W, h: h / H });
}
/** `typing`: the field being typed in, left as it is until it's done. */
function placeCrop(typing) {
  if (!st.crop.on) return;
  const c = st.crop, p = cropPx(), { width: W, height: H } = info.media;
  Object.assign(cbox.style, { left: c.x * 100 + "%", top: c.y * 100 + "%", width: c.w * 100 + "%", height: c.h * 100 + "%" });
  for (const [id, k] of Object.entries(CFIELD)) if (id !== typing) $(id).value = p[k];
  placePill();
  const mid = middle(p);
  $("ccenter").disabled = p.x === mid.x && p.y === mid.y;
}
/** The size sits in the crop's corner; on a small crop it moves just outside, off the handles. */
function placePill() {
  for (const id of ["cw", "ch"]) $(id).style.width = Math.max(2, $(id).value.length) + "ch";
  const pill = $("csize");
  if (pill.contains(document.activeElement)) return; // it stays put while a size is typed
  const V = $("vbox"), c = st.crop, VW = V.clientWidth, VH = V.clientHeight;
  const x = c.x * VW, y = c.y * VH, w = c.w * VW, h = c.h * VH, pw = pill.offsetWidth, ph = pill.offsetHeight;
  let left = 16, top = 16;
  if (w < pw + 32 || h < ph + 32) {
    left = 0;
    top = y + h + 6 + ph <= VH ? h + 6 : y - 6 - ph >= 0 ? -6 - ph : 16;
    if (top === 16) left = x + w + 6 + pw <= VW ? w + 6 : -6 - pw; // full height: beside it
  }
  // The box's border is inside its edge, hence the 1.5.
  pill.style.left = Math.min(VW - pw - 2, Math.max(2, x + left)) - x - 1.5 + "px";
  pill.style.top = Math.min(VH - ph - 2, Math.max(2, y + top)) - y - 1.5 + "px";
}
addEventListener("resize", () => { if (info && isV && st.crop.on) placePill(); });
const CFIELD = { cw: "w", ch: "h", cx: "x", cy: "y" };
const middle = (p) => ({ ...p, x: even((info.media.width - p.w) / 2), y: even((info.media.height - p.h) / 2) });
/** The crop `p` with one number typed in: a shape picked keeps its proportions, and the box stays inside the picture. */
function withNumber(p, k, v) {
  const { width: W, height: H } = info.media, f = RATIO[st.crop.shape], r = f ? f() : 0, n = { ...p };
  if (k === "x" || k === "y") n[k] = v;
  else {
    n[k] = Math.min(Math.max(16, v), k === "w" ? W : H);
    if (r && k === "w") n.h = n.w / r;
    if (r && k === "h") n.w = n.h * r;
    const over = Math.max(n.w / W, n.h / H, 1), under = Math.min(n.w / 16, n.h / 16, 1); // the other side wouldn't fit, or gets too small
    n.w = n.w / over / under; n.h = n.h / over / under;
    // A whole frame stays whole; anything else is even pixels.
    for (const [d, full] of [["w", W], ["h", H]]) n[d] = n[d] > full - 1 ? full : even(Math.round(n[d]));
  }
  n.x = even(Math.min(Math.max(0, n.x), W - n.w)); n.y = even(Math.min(Math.max(0, n.y), H - n.h));
  return n;
}
/** One change to the crop (typed, nudged, centered), with its own Undo step. */
function changeCrop(n, again) {
  const o = cropPx();
  if (["x", "y", "w", "h"].every((k) => o[k] === n[k])) return;
  if (!again) record();
  setCropPx(n);
  draw();
}
/** The largest box of the shape picked, around the same centre. */
function fitShape() {
  const c = st.crop, f = RATIO[c.shape];
  if (!f) return;
  const r = f(), cx = c.x + c.w / 2, cy = c.y + c.h / 2;
  let w = 1, h = frameAspect() / r;
  if (h > 1) { h = 1; w = r / frameAspect(); }
  c.w = w; c.h = h;
  c.x = Math.min(1 - w, Math.max(0, cx - w / 2));
  c.y = Math.min(1 - h, Math.max(0, cy - h / 2));
}
cbox.addEventListener("pointerdown", (e) => {
  if (e.button !== 0) return;
  e.stopPropagation();
  if (e.target.closest("#csize")) {
    if (e.target.tagName !== "INPUT") { e.preventDefault(); $("cw").focus(); }
    return; // typing a size, not dragging
  }
  e.preventDefault();
  if (document.activeElement) document.activeElement.blur(); // a number being typed counts first
  const before = snapshot();
  const box = $("vbox").getBoundingClientRect(), c0 = { ...st.crop };
  const h = e.target.dataset.h || null, W = info.media.width, H = info.media.height;
  const x0 = e.clientX, y0 = e.clientY, f = RATIO[st.crop.shape], ratio = f ? f() : 0;
  cbox.setPointerCapture(e.pointerId);
  let moved = false, at = e;
  const mark = (on) => cbox.querySelectorAll(".h").forEach((x) => x.classList.toggle("on", on.includes(x.dataset.h)));
  const apply = (both) => {
    const dx = (at.clientX - x0) / box.width, dy = (at.clientY - y0) / box.height, c = st.crop;
    if (!h) {
      c.x = Math.min(1 - c.w, Math.max(0, c0.x + dx)); c.y = Math.min(1 - c.h, Math.max(0, c0.y + dy));
    } else {
      const o = { x: c0.x * W, y: c0.y * H, w: c0.w * W, h: c0.h * H };
      const n = resizeCrop(o, h, dx * W, dy * H, { W, H, ratio, both, min: Math.max(16, 0.05 * Math.min(W, H)) });
      Object.assign(c, { x: n.x / W, y: n.y / H, w: n.w / W, h: n.h / H });
      mark(movingHandles(h, both));
    }
    placeCrop();
  };
  const mv = (ev) => { moved = true; at = ev; apply(bothKey(ev)); };
  // Ctrl (⌘) pressed or let go in the middle of a drag counts at once.
  const key = (ev) => { if (moved && (ev.key === "Control" || ev.key === "Meta")) apply(bothKey(ev)); };
  const up = () => {
    cbox.removeEventListener("pointermove", mv);
    for (const n of ["pointerup", "pointercancel"]) cbox.removeEventListener(n, up);
    for (const n of ["keydown", "keyup"]) document.removeEventListener(n, key);
    mark([]);
    if (moved) { hist.push(before); fut = []; setDirty(true); }
    draw();
  };
  if (h) mark(movingHandles(h, bothKey(e)));
  cbox.addEventListener("pointermove", mv);
  for (const n of ["pointerup", "pointercancel"]) cbox.addEventListener(n, up);
  for (const n of ["keydown", "keyup"]) document.addEventListener(n, key);
});
function sizeVbox() {
  if (!isV || !info) return;
  const stage = $("stage"), pad = 36, aw = stage.clientWidth - pad, ah = stage.clientHeight - pad, a = frameAspect();
  let w = aw, h = aw / a;
  if (h > ah) { h = ah; w = ah * a; }
  Object.assign($("vbox").style, { width: Math.max(10, w) + "px", height: Math.max(10, h) + "px" });
}

// ---------- timeline: seek, move and stretch parts ----------

tl.addEventListener("pointerdown", (e) => {
  if (e.button !== 0) return;
  e.preventDefault();
  const part = e.target.closest(".part"), edge = e.target.dataset.e;
  tl.setPointerCapture(e.pointerId);
  if (!part) {
    seek(tAt(e.clientX));
    const mv = (ev) => seek(tAt(ev.clientX));
    const up = () => { tl.removeEventListener("pointermove", mv); tl.removeEventListener("pointerup", up); };
    tl.addEventListener("pointermove", mv); tl.addEventListener("pointerup", up);
    return;
  }
  const i = +part.dataset.i, before = snapshot();
  st.sel = i;
  const p = st.parts[i], a0 = p.a, b0 = p.b, t0 = tAt(e.clientX), [lo, hi] = neighbours(i);
  let moved = false;
  const mv = (ev) => {
    const d = tAt(ev.clientX) - t0;
    if (Math.abs(d) > 0.0001) moved = true;
    if (edge === "a") { p.a = snap(Math.min(b0 - MIN, Math.max(lo, a0 + d))); seek(p.a); }
    else if (edge === "b") { p.b = snap(Math.max(a0 + MIN, Math.min(hi, b0 + d))); seek(p.b); }
    else { const w = b0 - a0; p.a = snap(Math.min(hi - w, Math.max(lo, a0 + d))); p.b = p.a + w; }
    drawParts();
  };
  const up = () => {
    tl.removeEventListener("pointermove", mv); tl.removeEventListener("pointerup", up);
    if (moved) { hist.push(before); fut = []; st.silChip = false; setDirty(true); } else seek(p.a);
    draw();
  };
  tl.addEventListener("pointermove", mv); tl.addEventListener("pointerup", up);
  draw();
});
/** While dragging: only the parts move; the plan is asked for when the drag ends. */
function drawParts() {
  for (const el of layer.querySelectorAll(".part")) {
    const p = st.parts[+el.dataset.i];
    el.style.left = (p.a / D) * 100 + "%"; el.style.width = ((p.b - p.a) / D) * 100 + "%";
  }
}

// ---------- playback ----------

function seek(t) {
  if (!media) return;
  media.currentTime = Math.min(D - 0.001, Math.max(0, t));
  tick();
}
function tick() {
  if (!media) return;
  const t = media.currentTime;
  ph.style.left = (t / D) * 100 + "%";
  $("cur").textContent = fmt(t);
  if (isV) {
    const inside = keptSpans().some(([a, b]) => t >= a - 0.02 && t < b);
    $("gap").hidden = inside;
    $("gap").firstElementChild.textContent = st.mode === "cut" ? "This part is cut out" : "Not in any part: left out";
  }
}
function frameLoop() {
  const t = media.currentTime;
  if (loop) {
    const p = st.parts[st.sel];
    if (p && (t >= p.b || t < p.a - 0.05)) media.currentTime = p.a;
  } else if (preview) {
    const k = keptSpans(), cur = k.find(([a, b]) => t >= a - 0.03 && t < b);
    if (!cur) {
      const nx = k.find(([a]) => a > t);
      if (nx) media.currentTime = nx[0];
      else { pause(); media.currentTime = k[0] ? k[0][0] : 0; }
    }
  }
  tick();
  if (playing) raf = requestAnimationFrame(frameLoop);
}
function play() {
  if (!media) return;
  if (preview) {
    const k = keptSpans();
    if (k.length && !k.some(([a, b]) => media.currentTime >= a && media.currentTime < b - 0.05)) media.currentTime = k[0][0];
  }
  if (loop) {
    const p = st.parts[st.sel];
    if (p && (media.currentTime < p.a || media.currentTime >= p.b - 0.05)) media.currentTime = p.a;
  }
  const pr = media.play();
  if (pr) pr.catch(() => {});
  playing = true;
  $("play").innerHTML = ICO.pause; $("play").setAttribute("aria-label", "Pause");
  cancelAnimationFrame(raf);
  raf = requestAnimationFrame(frameLoop);
}
function pause() {
  if (!media) return;
  media.pause();
  playing = false;
  $("play").innerHTML = ICO.play; $("play").setAttribute("aria-label", "Play");
  cancelAnimationFrame(raf);
  tick();
}
function syncToggles() {
  $("loop").setAttribute("aria-pressed", String(loop));
  $("prev").setAttribute("aria-pressed", String(preview));
}

// ---------- actions ----------

function addPart() {
  const t = media ? media.currentTime : 0, ps = sorted();
  let lo = 0, hi = D, inside = false;
  for (const p of ps) {
    if (p.b <= t) lo = p.b;
    else if (p.a > t) { hi = p.a; break; }
    else { inside = true; break; }
  }
  let a, b;
  if (inside) {
    // The playhead is in a part: the largest free stretch instead.
    const free = []; let x = 0;
    for (const p of ps) { if (p.a - x >= 1) free.push([x, p.a]); x = p.b; }
    if (D - x >= 1) free.push([x, D]);
    if (!free.length) return toast("There's no room for another part: shorten one first.");
    [a, b] = free.sort((m, n) => n[1] - n[0] - (m[1] - m[0]))[0];
    b = Math.min(b, a + Math.max(3, D / 10));
  } else {
    a = t; b = Math.min(hi, t + Math.max(3, D / 10));
    if (b - a < MIN * 2) a = Math.max(lo, b - Math.max(3, D / 10));
    if (b - a < MIN) return toast("There's no room for another part here.");
  }
  record();
  st.parts.push({ a: snap(a), b: snap(b), name: "" });
  st.sel = st.parts.length - 1;
  st.silChip = false;
  draw();
}
function setEdge(e) {
  const p = st.parts[st.sel];
  if (!p || !media) return;
  const t = snap(media.currentTime), [lo, hi] = neighbours(st.sel);
  record();
  if (e === "a") {
    p.a = Math.max(lo, Math.min(t, hi - MIN));
    if (p.b < p.a + MIN) p.b = Math.min(hi, p.a + Math.max(MIN, 3));
  } else {
    p.b = Math.min(hi, Math.max(t, lo + MIN));
    if (p.a > p.b - MIN) p.a = Math.max(lo, p.b - Math.max(MIN, 3));
  }
  st.silChip = false;
  draw();
}
function removePart(i) {
  if (st.parts.length < 2) return;
  record();
  st.parts.splice(i, 1);
  st.sel = Math.min(st.sel, st.parts.length - 1);
  draw();
}
function setMode(mode) {
  if (st.mode === mode) return;
  record();
  st.mode = mode;
  // Cut out with one part over everything would leave nothing: start with a part in the middle.
  if (mode === "cut" && st.parts.length === 1 && st.parts[0].b - st.parts[0].a > D - 0.2) {
    const w = Math.max(MIN, D / 5);
    st.parts[0] = { a: snap(D / 2 - w / 2), b: snap(D / 2 + w / 2), name: "" };
  }
  draw();
}
function cutSilence(keepAll) {
  const ps = sorted(), f = st.parts[ps[0].i], l = st.parts[ps[ps.length - 1].i];
  record();
  if (keepAll) { f.a = 0; l.b = D; st.silChip = false; }
  else if (info.silence && st.mode === "keep") {
    f.a = Math.max(f.a, info.silence[0]); l.b = Math.min(l.b, info.silence[1]);
    if (f.b - f.a < MIN) f.b = f.a + MIN;
    st.silChip = true;
  }
  draw();
}

let toastTimer;
function toast(text, ms = 4500) {
  const t = $("toast");
  t.textContent = text; t.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (t.hidden = true), ms);
}

async function save() {
  if (busy || $("save").disabled) return;
  pause();
  busy = true; summary();
  try {
    await invoke("trim_save", { ask: request() });
    const n = plan ? plan.outputs.length : 1;
    toast(`Saving ${n === 1 ? "1 file" : n + " files"} next to ${info.name}. The corner card shows when ${n === 1 ? "it's" : "they're"} done.`);
    setDirty(false);
  } catch (e) {
    toast(String(e && e.message ? e.message : e));
  } finally {
    busy = false; summary();
  }
}

// ---------- controls ----------

document.querySelectorAll("[data-mode]").forEach((b) => b.addEventListener("click", () => setMode(b.dataset.mode)));
$("play").addEventListener("click", () => (playing ? pause() : play()));
$("back").addEventListener("click", () => seek((media ? media.currentTime : 0) - frame()));
$("fwd").addEventListener("click", () => seek((media ? media.currentTime : 0) + frame()));
$("in").addEventListener("click", () => setEdge("a"));
$("out").addEventListener("click", () => setEdge("b"));
$("add").addEventListener("click", addPart);
$("add2").addEventListener("click", addPart);
$("loop").addEventListener("click", () => { loop = !loop; if (loop) preview = false; syncToggles(); });
$("prev").addEventListener("click", () => { preview = !preview; if (preview) { loop = false; play(); } syncToggles(); });
$("undo").addEventListener("click", undo);
$("redo").addEventListener("click", redo);
$("save").addEventListener("click", save);
$("crop").addEventListener("click", () => { record(); st.crop.on = !st.crop.on; if (st.crop.on) fitShape(); draw(); });
$("shape").addEventListener("change", () => { record(); st.crop.shape = $("shape").value; fitShape(); draw(); });
{
  const key = isMac ? "⌘" : "Ctrl";
  $("ctip").textContent = `Click the size on the crop to type one. ${key} while dragging moves the opposite side too. ${key} + arrows nudge by 2 px, with Shift 20 px.`;
}
$("ccenter").addEventListener("click", () => changeCrop(middle(cropPx())));
for (const [id, k] of Object.entries(CFIELD)) {
  const el = $(id);
  let from = null, before = "";
  const begin = () => { if (!from) { from = cropPx(); before = snapshot(); } };
  const end = () => {
    if (from && snapshot() !== before) { hist.push(before); if (hist.length > 100) hist.shift(); fut = []; setDirty(true); }
    from = null;
    draw(); // shows the number as it will be saved
  };
  // The box follows while typing; a number that can't be (yet) waits.
  el.addEventListener("input", () => {
    begin();
    if (id === "cw" || id === "ch") { el.value = el.value.replace(/\D/g, "").slice(0, 5); placePill(); }
    const v = Math.round(+el.value), { width: W, height: H } = info.media;
    if (el.value === "" || !(v >= (k === "w" || k === "h" ? 16 : 0)) || v > (k === "w" || k === "x" ? W : H)) return;
    setCropPx(withNumber(from, k, v));
    placeCrop(id);
    askPlan();
  });
  el.addEventListener("change", () => {
    begin();
    if (el.value !== "") setCropPx(withNumber(from, k, Math.round(+el.value)));
    end();
  });
  el.addEventListener("blur", (e) => {
    if (from) end();
    if (st.crop.on && !$("csize").contains(e.relatedTarget)) placePill();
  });
  el.addEventListener("focus", () => setTimeout(() => { if (document.activeElement === el) el.select(); }));
  el.addEventListener("keydown", (e) => {
    if (e.key === "Enter") el.blur(); // the blur takes the number over
    else if (e.key === "Escape" && from) { st = JSON.parse(before); from = null; draw(); el.blur(); }
    else if ((e.key === "ArrowUp" || e.key === "ArrowDown") && !e.altKey) {
      e.preventDefault();
      if (from) end();
      const p = cropPx();
      changeCrop(withNumber(p, k, p[k] + (e.key === "ArrowUp" ? 1 : -1) * (e.shiftKey ? 20 : 2)), e.repeat);
    }
  });
}
$("join").addEventListener("change", () => { record(); st.join = $("join").value === "join"; draw(); });
$("fmt").addEventListener("change", () => { record(); st.fmt = $("fmt").value; draw(); });
$("sil").addEventListener("click", () => cutSilence(false));
$("keepsil").addEventListener("click", () => cutSilence(true));
$("plist").addEventListener("click", (e) => {
  const del = e.target.closest("[data-del]");
  if (del) { removePart(+del.dataset.del); return; }
  const row = e.target.closest(".prow");
  if (!row || e.target.tagName === "INPUT") return;
  st.sel = +row.dataset.i;
  seek(st.parts[st.sel].a);
  draw();
});
$("plist").addEventListener("input", (e) => {
  if (e.target.dataset.name === undefined) return;
  st.parts[+e.target.dataset.name].name = e.target.value;
  setDirty(true);
  askPlan();
});
$("zoom").addEventListener("input", () => {
  zoom = +$("zoom").value;
  $("tlscroll").classList.toggle("zoomed", zoom > 1);
  for (const el of [$("ruler"), tl]) el.style.width = zoom * 100 + "%";
  ruler(); drawWave();
  // Keep the playhead in view.
  const sc = $("tlscroll");
  if (media) sc.scrollLeft = (media.currentTime / D) * tl.clientWidth - sc.clientWidth / 2;
});

document.addEventListener("keydown", (e) => {
  if (!info || e.target.tagName === "INPUT" || e.target.tagName === "SELECT") return;
  const k = e.key.toLowerCase(), mod = e.ctrlKey || e.metaKey;
  if (mod && k === "z") { e.preventDefault(); return e.shiftKey ? redo() : undo(); }
  if (mod && k === "y") { e.preventDefault(); return redo(); }
  if (mod && k === "s") { e.preventDefault(); return save(); }
  if (bothKey(e) && !e.altKey && k.startsWith("arrow") && isV && st.crop.on) {
    e.preventDefault();
    const d = e.shiftKey ? 20 : 2, p = cropPx(), { width: W, height: H } = info.media;
    p.x = even(Math.min(W - p.w, Math.max(0, p.x + (k === "arrowright" ? d : k === "arrowleft" ? -d : 0))));
    p.y = even(Math.min(H - p.h, Math.max(0, p.y + (k === "arrowdown" ? d : k === "arrowup" ? -d : 0))));
    return changeCrop(p, e.repeat);
  }
  if (mod || e.altKey) return;
  if (k === " ") { e.preventDefault(); playing ? pause() : play(); }
  else if (k === "i") setEdge("a");
  else if (k === "o") setEdge("b");
  else if (k === "n") addPart();
  else if (k === "l") { loop = !loop; if (loop) preview = false; syncToggles(); }
  else if (k === "p") { preview = !preview; if (preview) { loop = false; play(); } syncToggles(); }
  else if (k === "delete" || k === "backspace") { e.preventDefault(); removePart(st.sel); }
  else if (k === "arrowleft") { e.preventDefault(); seek((media ? media.currentTime : 0) - (e.shiftKey ? 1 : frame())); }
  else if (k === "arrowright") { e.preventDefault(); seek((media ? media.currentTime : 0) + (e.shiftKey ? 1 : frame())); }
});

// ---------- start ----------

/** Loads the file into the player; resolves false when this window can't play it. */
function load(url) {
  return new Promise((resolve) => {
    let done = false;
    const finish = (ok) => { if (!done) { done = true; resolve(ok); } };
    media.onerror = () => finish(false);
    media.onloadedmetadata = () => finish(!isV || media.videoWidth > 0);
    media.src = url;
    media.load();
    setTimeout(() => finish(media.readyState >= 1 && (!isV || media.videoWidth > 0)), 8000);
  });
}

async function main() {
  $("play").innerHTML = ICO.play;
  if (tauri) {
    tauri.event.listen("editor-close-requested", () => {
      if (!dirty || window.confirm("Close without saving this trim?")) invoke("trim_close");
    });
  }
  try {
    info = await invoke("trim_file");
    if (info.accent) document.documentElement.style.setProperty("--accent", info.accent);
    const m = info.media;
    D = m.duration; FPS = m.fps > 0 ? m.fps : 30; isV = m.kind === "video";
    stem = info.name.replace(/\.[^.]+$/, "") || info.name;
    setDirty(false);
    $("dur").textContent = fmt(D);
    $("main").classList.toggle("audio", !isV);
    $("stage").hidden = !isV;
    $("strip").hidden = !isV;
    $("crop").hidden = !isV;
    $("sil").hidden = isV;
    $("sil").disabled = !info.silence;
    if (!info.silence) $("sil").title = "No quiet start or end found";
    for (const [id, label] of info.formats) {
      const o = document.createElement("option");
      o.value = id; o.textContent = label;
      $("fmt").appendChild(o);
    }
    st.fmt = info.format;
    // Audio opens with the quiet ends already left out; video with the whole clip as one part.
    st.parts = [info.silence && !isV ? { a: info.silence[0], b: info.silence[1], name: "" } : { a: 0, b: D, name: "" }];
    st.silChip = !!(info.silence && !isV);
    if (info.silence) {
      $("chip-text").textContent = `Silence left out: ${len(info.silence[0])} at the start, ${len(D - info.silence[1])} at the end.`;
    }
    media = isV ? $("video") : $("audio");
    media.addEventListener("ended", pause);
    let ok = await load(MEDIA + info.src);
    if (!ok) {
      // A file the window can't play (H.265 without the codec, ProRes, AVI…): a copy just for looking.
      $("loading-text").textContent = `This window can't play ${info.name} as it is, so a small copy is made to look at. The cuts are made on the original.`;
      let un;
      if (tauri) un = await tauri.event.listen("trim-preview", (e) => { $("loading-text").textContent = `Making a copy this window can play… ${Math.round(e.payload * 100)}%\nThe cuts are made on the original.`; });
      await invoke("trim_preview");
      if (un) un();
      ok = await load(MEDIA + info.src + "?preview");
      if (!ok) throw new Error("This file can't be played here, so it can't be trimmed in this window.");
    }
    $("loading").hidden = true;
    sizeVbox(); ruler();
    new ResizeObserver(() => { sizeVbox(); ruler(); drawWave(); }).observe($("main"));
    matchMedia("(prefers-color-scheme: dark)").addEventListener("change", drawWave);
    seek(st.parts[0].a);
    draw();
    // Pictures along the timeline and the sound's shape come in after the window is usable.
    invoke("trim_peaks", { count: isV ? 900 : 2400 }).then((p) => { peaks = p; drawWave(); }).catch(() => {});
    if (isV) {
      const n = 20;
      $("strip").innerHTML = "<i></i>".repeat(n);
      invoke("trim_strip", { count: n }).then((list) => {
        $("strip").innerHTML = list.map((u) => (u ? `<img alt="" src="${u}">` : "<i></i>")).join("");
      }).catch(() => {});
    }
  } catch (e) {
    $("loading").querySelector(".spin").hidden = true;
    $("loading-text").textContent = String(e && e.message ? e.message : e);
  }
}

// ---------- opened in a normal browser: a sample, so the design can be checked ----------
function demo(cmd, args) {
  const q = new URLSearchParams(location.search);
  const kind = q.get("audio") !== null ? "audio" : "video";
  const r = {
    trim_file: () => ({
      name: kind === "audio" ? "voice note.m4a" : "Valorant clip.mp4",
      accent: null,
      src: q.get("src") || "sample.mp4",
      media: { kind, ext: kind === "audio" ? "m4a" : "mp4", duration: +(q.get("d") || 20), width: 1920, height: 1080, fps: 30, vcodec: "h264", acodec: "aac", pixFmt: "yuv420p", audioKbps: 192, keyGap: 2 },
      formats: kind === "audio" ? [["same", "Same as original (M4A)"], ["mp3", "MP3"], ["wav", "WAV"], ["flac", "FLAC"], ["m4a", "M4A"], ["opus", "OPUS"]] : [["same", "Same as original (MP4)"], ["mp4", "MP4"], ["webm", "WEBM"], ["mov", "MOV"], ["gif", "GIF"], ["mp3", "MP3 (sound only)"]],
      format: "same",
      silence: kind === "audio" ? [1.4, 18.5] : null,
    }),
    trim_plan: () => {
      const a = args.ask, kept = (() => {
        const ps = [...a.parts].sort((x, y) => x.a - y.a);
        if (a.mode === "keep") return ps.map((p) => [p.a, p.b]);
        const k = []; let t = 0;
        for (const p of ps) { if (p.a > t + 0.1) k.push([t, p.a]); t = Math.max(t, p.b); }
        if (D > t + 0.1) k.push([t, D]);
        return k;
      })();
      const total = kept.reduce((s, [x, y]) => s + y - x, 0), ext = a.format === "same" ? (kind === "audio" ? "m4a" : "mp4") : a.format;
      const sep = a.mode === "keep" && kept.length > 1 && !a.join;
      const outputs = sep ? kept.map(([x, y], i) => ({ stem: [...a.parts].sort((p, q2) => p.a - q2.a)[i].name || `${stem} - ${i + 1}`, ext, segments: [[x, y]], seconds: y - x })) : [{ stem: `${stem} (${a.crop && kept.length === 1 && kept[0][0] < 0.05 && kept[0][1] > D - 0.05 && ext !== "mp3" ? "cropped" : "trimmed"})`, ext, segments: kept, seconds: total }];
      const unchanged = kept.length === 1 && kept[0][0] < 0.05 && kept[0][1] > D - 0.05 && a.format === "same" && !a.crop;
      const crop = a.crop ? { x: 0, y: 0, w: Math.round((a.crop[2] * 1920) / 2) * 2, h: Math.round((a.crop[3] * 1080) / 2) * 2 } : null;
      const how = kind === "audio" ? "Quick, sound untouched: cut in place, nothing re-encoded." : crop ? "Re-encoded (Crop is on) to H.264 at the Balanced video quality. Every frame is encoded, so it takes a while." : "Quick, picture untouched. Only the frames between each of the cuts and the nearest keyframe (up to 2.0 s here) are re-encoded; the rest is copied. Sound copied.";
      if (!kept.length) throw new Error("Nothing would be left: the parts cut out cover the whole file.");
      return { outputs, kept: total, removed: D - total, method: "smart", how, crop, unchanged, keptParts: kept };
    },
    trim_peaks: () => Array.from({ length: args.count }, (_, i) => { const t = (i / args.count) * D; return t < 1.6 || t > 18.3 ? 0.004 : 0.45 * (0.35 + 0.65 * Math.abs(Math.sin(Math.PI * 0.45 * t))); }),
    trim_strip: () => [],
    trim_save: () => 1,
  }[cmd];
  if (!r) return Promise.reject(new Error("Not in the browser sample"));
  try { return Promise.resolve(r()); } catch (e) { return Promise.reject(e); }
}

main();
