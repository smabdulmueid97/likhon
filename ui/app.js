"use strict";
/* Likhon editor UI. T7 checkpoint skeleton.
   The document lives in Rust through Tauri commands. In a plain
   browser preview a small local fallback keeps the layout and
   flows testable. No network calls are made from this page. */
const invoke = window.__TAURI__?.core?.invoke;
const $ = (id) => document.querySelector(id);
const SAMPLE = "1\n00:00:00,000 --> 00:00:01,500\nআমি বাংলায় কথা বলি।\n\n2\n00:00:01,600 --> 00:00:03,200\nأنا أتحدث العربية.\n\n3\n00:00:03,300 --> 00:00:05,000\nমিশ্র বাংলা and العربية line\n";

function formatMs(ms, sep = ",") {
  const h = Math.floor(ms / 3600000), m = Math.floor(ms / 60000) % 60;
  const s = Math.floor(ms / 1000) % 60, milli = Math.floor(ms % 1000);
  const pad = (n, w = 2) => String(n).padStart(w, "0");
  return `${pad(h)}:${pad(m)}:${pad(s)}${sep}${pad(milli, 3)}`;
}
function parseMs(value) {
  const match = /^(\d+):(\d{2}):(\d{2})[,.](\d{3})$/.exec(String(value).trim());
  if (!match) return null;
  const [, h, m, s, milli] = match.map(Number);
  if (m >= 60 || s >= 60) return null;
  return ((h * 60 + m) * 60 + s) * 1000 + milli;
}
function langOf(text) {
  if (/[\u0980-\u09ff]/.test(text)) return "bn";
  if (/[\u0600-\u06ff]/.test(text)) return "ar";
  return "en";
}
function activeCueAt(cues, ms) {
  return cues.findIndex((cue) => cue.start_ms <= ms && ms < cue.end_ms);
}
/* Window of rows to render around the active cue, so a 10,000 cue
   list stays fast. Returns [start, end) row positions. */
function listWindow(total, centre, size = 120) {
  if (total <= size) return [0, total];
  const start = Math.max(0, Math.min(centre - Math.floor(size / 2), total - size));
  return [start, start + size];
}

/* Local fallback document, browser preview only. */
const local = {
  cues: [], issues: [], dirty: false, undoStack: [], redoStack: [], saved: "",
  snapshot() {
    return { format: "srt", dirty: this.dirty, can_undo: this.undoStack.length > 0,
      can_redo: this.redoStack.length > 0, cues: this.cues, issues: this.issues };
  },
  recompute() {
    this.issues = [];
    this.cues.forEach((cue, i) => {
      if (/ {2}/.test(cue.text)) this.issues.push({ cue: i, code: "TX03", severity: "warning",
        message: "Double space", suggestion: cue.text.replace(/ {2,}/g, " ") });
    });
    this.dirty = JSON.stringify(this.cues) !== this.saved;
  },
  commit(next) {
    this.undoStack.push(JSON.stringify(this.cues));
    if (this.undoStack.length > 100) this.undoStack.shift();
    this.redoStack = []; this.cues = next; this.recompute();
  },
  open(text) {
    const blocks = text.replace(/^\uFEFF/, "").split(/\n\s*\n/);
    this.cues = [];
    for (const block of blocks) {
      const lines = block.split("\n").filter((l) => l.length);
      const at = lines.findIndex((l) => l.includes("-->"));
      if (at < 0) continue;
      const [a, b] = lines[at].split("-->").map((x) => parseMs(x.trim().split(" ")[0]));
      if (a === null || b === null || b <= a) throw new Error("bad timing line");
      this.cues.push({ index: this.cues.length + 1, start_ms: a, end_ms: b, text: lines.slice(at + 1).join("\n") });
    }
    this.undoStack = []; this.redoStack = [];
    this.saved = JSON.stringify(this.cues); this.recompute();
    return this.snapshot();
  },
};

let state = { cues: [], issues: [], dirty: false, can_undo: false, can_redo: false };
let selected = -1;
let playheadMs = 0;
let mediaUrl = null;

async function command(name, args, localFn) {
  try {
    state = invoke ? await invoke(name, args) : localFn();
    $("#sheet-error").textContent = "";
  } catch (error) {
    $("#sheet-error").textContent = String(error?.message || error);
  }
  render();
}

function render() {
  $("#dirty").hidden = !state.dirty;
  $("#undo").disabled = !state.can_undo;
  $("#redo").disabled = !state.can_redo;
  $("#clock").textContent = formatMs(playheadMs);
  const active = activeCueAt(state.cues, playheadMs);
  $("#overlay").textContent = active >= 0 ? state.cues[active].text : "";
  if (active >= 0) $("#overlay").lang = langOf(state.cues[active].text);
  const [from, to] = listWindow(state.cues.length, Math.max(active, selected, 0));
  const list = $("#cue-list");
  list.innerHTML = "";
  for (let i = from; i < to; i++) {
    const cue = state.cues[i];
    const li = document.createElement("li");
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "cue" + (i === active ? " active" : "") + (i === selected ? " selected" : "");
    btn.dataset.cue = i;
    const when = document.createElement("span");
    when.className = "when";
    when.textContent = `${i + 1}  ${formatMs(cue.start_ms)} --> ${formatMs(cue.end_ms)}`;
    const text = document.createElement("span");
    text.className = "text"; text.dir = "auto"; text.lang = langOf(cue.text);
    text.textContent = cue.text || "(empty)";
    btn.append(when, text);
    btn.addEventListener("click", () => selectCue(i, true));
    li.append(btn); list.append(li);
  }
  $("#issue-count").textContent = state.issues.length ? `(${state.issues.length})` : "";
  const issues = $("#issue-list");
  issues.innerHTML = "";
  for (const item of state.issues) {
    const li = document.createElement("li");
    const code = document.createElement("span"); code.className = "code"; code.textContent = item.code;
    const msg = document.createElement("span"); msg.textContent = `Cue ${item.cue + 1}: ${item.message}`;
    li.append(code, msg);
    if (item.suggestion) {
      const fix = document.createElement("button"); fix.type = "button"; fix.textContent = "Apply fix";
      fix.addEventListener("click", () => command("document_apply_suggestion",
        { cue: item.cue, suggestion: item.suggestion },
        () => { const next = structuredClone(local.cues); next[item.cue].text = item.suggestion; local.commit(next); return local.snapshot(); }));
      li.append(fix);
    }
    li.addEventListener("click", () => selectCue(item.cue, true));
    issues.append(li);
  }
  if (selected >= 0 && state.cues[selected]) fillSheet();
}

function fillSheet() {
  const cue = state.cues[selected];
  $("#sheet-title").textContent = `Cue ${selected + 1}`;
  if (document.activeElement !== $("#sheet-text")) $("#sheet-text").value = cue.text;
  $("#sheet-text").lang = langOf(cue.text);
  if (document.activeElement !== $("#sheet-start")) $("#sheet-start").value = formatMs(cue.start_ms);
  if (document.activeElement !== $("#sheet-end")) $("#sheet-end").value = formatMs(cue.end_ms);
}
function selectCue(i, openSheet) {
  selected = i;
  if (openSheet) $("#edit-sheet").hidden = false;
  render();
  document.querySelector(`[data-cue="${i}"]`)?.scrollIntoView({ block: "nearest" });
}

let editTimer = null;
$("#sheet-text").addEventListener("input", (event) => {
  clearTimeout(editTimer);
  const cue = selected, text = event.target.value;
  editTimer = setTimeout(() => command("document_edit_text", { cue, text },
    () => { const next = structuredClone(local.cues); next[cue].text = text; local.commit(next); return local.snapshot(); }), 300);
});
for (const field of ["start", "end"]) {
  $(`#sheet-${field}`).addEventListener("change", (event) => {
    const cue = selected, value = event.target.value;
    if (parseMs(value) === null) { $("#sheet-error").textContent = "Use hh:mm:ss,mmm. Nothing changed."; render(); return; }
    command("document_set_time", { cue, field, value }, () => {
      const next = structuredClone(local.cues);
      next[cue][field === "start" ? "start_ms" : "end_ms"] = parseMs(value);
      if (next[cue].end_ms <= next[cue].start_ms) throw new Error("end must be after start");
      local.commit(next); return local.snapshot();
    });
  });
}
document.querySelectorAll("[data-nudge]").forEach((btn) => btn.addEventListener("click", () => {
  const [field, delta] = btn.dataset.nudge.split(":");
  const cue = selected;
  command("document_nudge", { cue, field, deltaMs: Number(delta) }, () => {
    const next = structuredClone(local.cues);
    const key = field === "start" ? "start_ms" : "end_ms";
    next[cue][key] = Math.max(0, next[cue][key] + Number(delta));
    if (next[cue].end_ms <= next[cue].start_ms) throw new Error("end must be after start");
    local.commit(next); return local.snapshot();
  });
}));
$("#sheet-split").addEventListener("click", () => {
  const cue = selected;
  const byte = new TextEncoder().encode($("#sheet-text").value.slice(0, $("#sheet-text").selectionStart)).length;
  command("document_split", { cue, atMs: playheadMs, textByte: byte }, () => { throw new Error("split needs the app build"); });
});
$("#sheet-merge").addEventListener("click", () => command("document_merge_next", { cue: selected },
  () => { throw new Error("merge needs the app build"); }));
$("#sheet-delete").addEventListener("click", () => command("document_delete", { cue: selected },
  () => { const next = structuredClone(local.cues); next.splice(selected, 1); local.commit(next); selected = -1; $("#edit-sheet").hidden = true; return local.snapshot(); }));
$("#sheet-close").addEventListener("click", () => { $("#edit-sheet").hidden = true; });
$("#add-cue").addEventListener("click", () => command("document_add_at", { playheadMs },
  () => { throw new Error("add cue needs the app build"); }));
$("#shift-back").addEventListener("click", () => shiftAll(-100));
$("#shift-fwd").addEventListener("click", () => shiftAll(100));
function shiftAll(deltaMs) {
  command("document_shift_all", { deltaMs }, () => {
    const next = structuredClone(local.cues);
    next.forEach((cue) => { const applied = Math.max(deltaMs, -cue.start_ms); cue.start_ms += applied; cue.end_ms += applied; });
    local.commit(next); return local.snapshot();
  });
}
$("#undo").addEventListener("click", () => command("document_undo", {}, () => {
  if (!local.undoStack.length) return local.snapshot();
  local.redoStack.push(JSON.stringify(local.cues));
  local.cues = JSON.parse(local.undoStack.pop()); local.recompute(); return local.snapshot();
}));
$("#redo").addEventListener("click", () => command("document_redo", {}, () => {
  if (!local.redoStack.length) return local.snapshot();
  local.undoStack.push(JSON.stringify(local.cues));
  local.cues = JSON.parse(local.redoStack.pop()); local.recompute(); return local.snapshot();
}));

async function openSubtitles(text) {
  if (state.dirty && !window.confirm("Unsaved changes. Open another file anyway?")) return;
  selected = -1; $("#edit-sheet").hidden = true;
  await command("document_open", { text }, () => local.open(text));
}
$("#open-subs").addEventListener("change", async (event) => {
  const file = event.target.files[0];
  if (file) await openSubtitles(await file.text());
  event.target.value = "";
});
$("#open-media").addEventListener("change", (event) => {
  const file = event.target.files[0];
  if (!file) return;
  if (mediaUrl) URL.revokeObjectURL(mediaUrl);
  mediaUrl = URL.createObjectURL(file);
  const media = $("#media");
  media.src = mediaUrl;
  $("#media-note").textContent = file.name;
  media.onerror = () => { $("#media-note").textContent = "This build cannot play that file. Editing still works."; };
  event.target.value = "";
});
const media = $("#media");
media.addEventListener("timeupdate", () => { playheadMs = Math.floor(media.currentTime * 1000); render(); });
$("#play").addEventListener("click", () => {
  if (media.paused) { media.play().catch(() => { $("#media-note").textContent = "Open a media file first, or this build cannot play it."; }); $("#play").textContent = "Pause"; }
  else { media.pause(); $("#play").textContent = "Play"; }
});

async function exportAs(format) {
  let text;
  if (invoke) text = await invoke("document_export", { format });
  else if (format === "srt") text = state.cues.map((cue, i) => `${i + 1}\n${formatMs(cue.start_ms)} --> ${formatMs(cue.end_ms)}\n${cue.text}\n`).join("\n");
  else text = "WEBVTT\n\n" + state.cues.map((cue) => `${formatMs(cue.start_ms, ".")} --> ${formatMs(cue.end_ms, ".")}\n${cue.text}\n`).join("\n");
  const url = URL.createObjectURL(new Blob([text], { type: "text/plain;charset=utf-8" }));
  const a = document.createElement("a"); a.href = url; a.download = `likhon.${format}`; a.click();
  URL.revokeObjectURL(url);
  if (invoke) state = await invoke("document_mark_saved", {});
  else { local.saved = JSON.stringify(local.cues); local.recompute(); state = local.snapshot(); }
  render();
}
$("#export-srt").addEventListener("click", () => exportAs("srt"));
$("#export-vtt").addEventListener("click", () => exportAs("vtt"));
window.addEventListener("beforeunload", (event) => { if (state.dirty) event.preventDefault(); });
document.addEventListener("keydown", (event) => {
  const typing = /INPUT|TEXTAREA/.test(document.activeElement?.tagName || "");
  if (event.code === "Space" && !typing) { event.preventDefault(); $("#play").click(); }
  if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "s") { event.preventDefault(); exportAs("srt"); }
  if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "z") { event.preventDefault(); $("#undo").click(); }
  if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "y") { event.preventDefault(); $("#redo").click(); }
});
$("#about-open").addEventListener("click", () => $("#about").showModal());
$("#about-close").addEventListener("click", () => $("#about").close());

async function load() {
  try {
    if (invoke) {
      const info = await invoke("app_info");
      $("#about-version").textContent = info.version;
      $("#about-platform").textContent = info.platform;
      const warnings = { windows: "Windows: unsigned build. SmartScreen may warn on first run.",
        macos: "macOS: unsigned build. Gatekeeper may block first open.",
        android: "Android: debug signed build. Allow unknown sources to install.",
        ios: "iOS: unsigned build, sideload only. Apps signed with a free Apple ID expire after 7 days." };
      if (warnings[info.platform]) $("#about-warning").textContent = warnings[info.platform];
    } else $("#about-platform").textContent = navigator.platform || "web preview";
  } catch { $("#about-platform").textContent = "web preview"; }
  await openSubtitles(SAMPLE);
}
load();
