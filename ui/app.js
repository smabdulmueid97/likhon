"use strict";
(() => {
  // ui/src/types.ts
  function formatMs(ms, sep = ",") {
    const h = Math.floor(ms / 36e5);
    const m = Math.floor(ms / 6e4) % 60;
    const s = Math.floor(ms / 1e3) % 60;
    const milli = Math.floor(ms % 1e3);
    const pad = (n, w = 2) => String(n).padStart(w, "0");
    return `${pad(h)}:${pad(m)}:${pad(s)}${sep}${pad(milli, 3)}`;
  }
  function parseMs(value) {
    const match = /^(\d+):(\d{2}):(\d{2})[,.](\d{3})$/.exec(value.trim());
    if (!match) return null;
    const h = Number(match[1]);
    const m = Number(match[2]);
    const s = Number(match[3]);
    const milli = Number(match[4]);
    if (m >= 60 || s >= 60) return null;
    return ((h * 60 + m) * 60 + s) * 1e3 + milli;
  }
  function langOf(text) {
    if (/[\u0980-\u09ff]/.test(text)) return "bn";
    if (/[\u0600-\u06ff]/.test(text)) return "ar";
    return "en";
  }
  function activeCueAt(cues, ms) {
    return cues.findIndex((cue) => cue.start_ms <= ms && ms < cue.end_ms);
  }
  function listWindow(total, centre, size = 120) {
    if (total <= size) return [0, total];
    const start = Math.max(
      0,
      Math.min(centre - Math.floor(size / 2), total - size)
    );
    return [start, start + size];
  }
  function graphemeCount(text) {
    const segmenter = new Intl.Segmenter(void 0, {
      granularity: "grapheme"
    });
    let count = 0;
    for (const _part of segmenter.segment(text)) count += 1;
    return count;
  }

  // ui/src/mock.ts
  var MAX_UNDO = 100;
  var MAX_CHARS_PER_LINE = 42;
  var MAX_LINES_PER_CUE = 2;
  var MAX_CHARS_PER_SECOND = 17;
  function cloneCues(cues) {
    return cues.map((cue) => ({ ...cue }));
  }
  function renumber(cues) {
    cues.forEach((cue, i) => {
      cue.index = i + 1;
    });
  }
  function parseTiming(line) {
    const parts = line.split("-->");
    if (parts.length !== 2) throw new Error(`invalid cue: ${line}`);
    const start = parseMs((parts[0] ?? "").trim());
    const end = parseMs((parts[1] ?? "").trim().split(/\s+/)[0] ?? "");
    if (start === null || end === null) {
      throw new Error(`invalid timestamp: ${line}`);
    }
    if (end <= start) {
      throw new Error(`cue end ${end}ms is not after start ${start}ms`);
    }
    return [start, end];
  }
  function blocks(text) {
    const clean = text.replace(/^\uFEFF/, "");
    const out = [];
    let current = [];
    for (const raw of clean.split("\n")) {
      const line = raw.endsWith("\r") ? raw.slice(0, -1) : raw;
      if (line.trim() === "") {
        if (current.length > 0) out.push(current);
        current = [];
      } else {
        current.push(line);
      }
    }
    if (current.length > 0) out.push(current);
    return out;
  }
  function parseSubtitles(text) {
    const head = text.replace(/^\uFEFF/, "");
    if (head.startsWith("WEBVTT")) {
      const cues2 = [];
      for (const block of blocks(text).slice(1)) {
        const first = block[0] ?? "";
        if (first === "NOTE" || first.startsWith("NOTE ") || first === "STYLE" || first === "REGION") {
          continue;
        }
        const at = first.includes("-->") ? 0 : 1;
        const timing = block[at];
        if (timing === void 0) throw new Error("invalid cue: no timing line");
        const [start, end] = parseTiming(timing);
        cues2.push({
          index: cues2.length + 1,
          start_ms: start,
          end_ms: end,
          text: block.slice(at + 1).join("\n")
        });
      }
      return { format: "vtt", cues: cues2 };
    }
    const cues = [];
    for (const block of blocks(text)) {
      const first = block[0] ?? "";
      const isIndex = /^\d+$/.test(first.trim());
      const at = isIndex ? 1 : 0;
      const timing = block[at];
      if (timing === void 0) {
        throw new Error("invalid cue: index with no timing line");
      }
      const [start, end] = parseTiming(timing);
      cues.push({
        index: isIndex ? Number(first.trim()) : cues.length + 1,
        start_ms: start,
        end_ms: end,
        text: block.slice(at + 1).join("\n")
      });
    }
    return { format: "srt", cues };
  }
  function writeSrt(cues) {
    return cues.map(
      (cue, i) => `${cue.index === 0 ? i + 1 : cue.index}
${formatMs(cue.start_ms)} --> ${formatMs(cue.end_ms)}
${cue.text}

`
    ).join("");
  }
  function writeVtt(cues) {
    return "WEBVTT\n\n" + cues.map(
      (cue) => `${formatMs(cue.start_ms, ".")} --> ${formatMs(cue.end_ms, ".")}
${cue.text}

`
    ).join("");
  }
  function mockIssues(cues) {
    const out = [];
    cues.forEach((cue, position) => {
      const text = cue.text;
      const lines = text === "" ? 0 : text.split("\n").length;
      if (lines > MAX_LINES_PER_CUE) {
        out.push({
          cue: position,
          code: "TX05",
          severity: "warning",
          message: `cue has more than ${MAX_LINES_PER_CUE} lines`,
          suggestion: null,
          start: 0
        });
      }
      const duration = cue.end_ms - cue.start_ms;
      if (duration > 0 && graphemeCount(text) * 1e3 > MAX_CHARS_PER_SECOND * duration) {
        out.push({
          cue: position,
          code: "TX06",
          severity: "warning",
          message: `cue reads faster than ${MAX_CHARS_PER_SECOND} characters per second`,
          suggestion: null,
          start: 0
        });
      }
      let offset = 0;
      for (const line of text.split("\n")) {
        if (graphemeCount(line) > MAX_CHARS_PER_LINE) {
          out.push({
            cue: position,
            code: "TX04",
            severity: "warning",
            message: `subtitle line longer than ${MAX_CHARS_PER_LINE} grapheme clusters`,
            suggestion: null,
            start: offset
          });
        }
        offset += line.length + 1;
      }
      for (let i = 0; i < text.length; i += 1) {
        if (text[i] !== " ") continue;
        const nextIsSpace = text[i + 1] === " ";
        const atEdge = i === 0 || text[i - 1] === "\n" || i + 1 >= text.length || text[i + 1] === "\n";
        if (nextIsSpace || atEdge) {
          out.push({
            cue: position,
            code: "TX03",
            severity: "warning",
            message: "extra space at a line edge or doubled space",
            suggestion: text.slice(0, i) + text.slice(i + 1),
            start: i
          });
        }
      }
    });
    out.sort((a, b) => a.cue - b.cue || a.start - b.start || a.code.localeCompare(b.code));
    return out.map(({ start: _start, ...issue }) => issue);
  }
  var MockDocument = class {
    cues = [];
    format = "srt";
    saved = [];
    undoStack = [];
    redoStack = [];
    snapshot() {
      return {
        format: this.format,
        dirty: JSON.stringify(this.cues) !== JSON.stringify(this.saved),
        can_undo: this.undoStack.length > 0,
        can_redo: this.redoStack.length > 0,
        cues: cloneCues(this.cues),
        issues: mockIssues(this.cues)
      };
    }
    commit(next) {
      if (JSON.stringify(next) === JSON.stringify(this.cues)) return;
      this.undoStack.push(cloneCues(this.cues));
      if (this.undoStack.length > MAX_UNDO) this.undoStack.shift();
      this.redoStack = [];
      this.cues = next;
    }
    open(text) {
      const parsed = parseSubtitles(text);
      this.format = parsed.format;
      this.cues = parsed.cues;
      this.saved = cloneCues(parsed.cues);
      this.undoStack = [];
      this.redoStack = [];
      return this.snapshot();
    }
    cueAt(position) {
      const cue = this.cues[position];
      if (cue === void 0) throw new Error(`invalid cue: cue ${position} is out of range`);
      return cue;
    }
  };
  function num(args, key) {
    const value = args[key];
    if (typeof value !== "number") throw new Error(`arg ${key} must be a number`);
    return value;
  }
  function str(args, key) {
    const value = args[key];
    if (typeof value !== "string") throw new Error(`arg ${key} must be text`);
    return value;
  }
  var MockBackend = class {
    isMock = true;
    document = new MockDocument();
    opened = false;
    cancelled = false;
    progressHandler = null;
    /* Paths the mock dialog hands back, in order. Tests set
       these. The page falls back to a file input in a browser. */
    dialogPaths = [];
    async onTranscribeProgress(handler) {
      this.progressHandler = handler;
    }
    doc() {
      if (!this.opened) throw new Error("no document open");
      return this.document;
    }
    async invoke(name, args = {}) {
      const result = await this.dispatch(name, args);
      return result;
    }
    async dispatch(name, args) {
      switch (name) {
        case "app_info": {
          const info = {
            name: "Likhon",
            version: "0.1.0",
            platform: "web preview",
            core_cues: 0
          };
          return info;
        }
        case "plugin:dialog|open": {
          return this.dialogPaths.shift() ?? null;
        }
        case "transcribe_cancel": {
          this.cancelled = true;
          return null;
        }
        case "transcribe": {
          return this.transcribe(args);
        }
        case "document_open": {
          const snapshot = this.document.open(str(args, "text"));
          this.opened = true;
          return snapshot;
        }
        case "document_export": {
          const format = str(args, "format");
          if (format === "srt") return writeSrt(this.doc().cues);
          if (format === "vtt") return writeVtt(this.doc().cues);
          throw new Error("format must be srt or vtt");
        }
        case "document_mark_saved": {
          const doc = this.doc();
          doc.saved = cloneCues(doc.cues);
          return doc.snapshot();
        }
        case "document_undo": {
          const doc = this.doc();
          const previous = doc.undoStack.pop();
          if (previous !== void 0) {
            doc.redoStack.push(cloneCues(doc.cues));
            doc.cues = previous;
          }
          return doc.snapshot();
        }
        case "document_redo": {
          const doc = this.doc();
          const next = doc.redoStack.pop();
          if (next !== void 0) {
            doc.undoStack.push(cloneCues(doc.cues));
            doc.cues = next;
          }
          return doc.snapshot();
        }
        case "document_edit_text": {
          const doc = this.doc();
          const position = num(args, "cue");
          doc.cueAt(position);
          const next = cloneCues(doc.cues);
          const cue = next[position];
          if (cue !== void 0) cue.text = str(args, "text");
          doc.commit(next);
          return doc.snapshot();
        }
        case "document_apply_suggestion": {
          const doc = this.doc();
          const position = num(args, "cue");
          doc.cueAt(position);
          const next = cloneCues(doc.cues);
          const cue = next[position];
          if (cue !== void 0) cue.text = str(args, "suggestion");
          doc.commit(next);
          return doc.snapshot();
        }
        case "document_set_time": {
          const doc = this.doc();
          const position = num(args, "cue");
          const field = str(args, "field");
          const ms = parseMs(str(args, "value"));
          if (ms === null) throw new Error(`invalid timestamp: ${str(args, "value")}`);
          const next = cloneCues(doc.cues);
          const cue = next[position];
          if (cue === void 0) throw new Error(`invalid cue: cue ${position} is out of range`);
          if (field === "start") {
            if (ms >= cue.end_ms) throw new Error(`cue end ${cue.end_ms}ms is not after start ${ms}ms`);
            cue.start_ms = ms;
          } else if (field === "end") {
            if (ms <= cue.start_ms) throw new Error(`cue end ${ms}ms is not after start ${cue.start_ms}ms`);
            cue.end_ms = ms;
          } else {
            throw new Error("field must be start or end");
          }
          doc.commit(next);
          return doc.snapshot();
        }
        case "document_nudge": {
          const doc = this.doc();
          const position = num(args, "cue");
          const field = str(args, "field");
          const delta = num(args, "deltaMs");
          const next = cloneCues(doc.cues);
          const cue = next[position];
          if (cue === void 0) throw new Error(`invalid cue: cue ${position} is out of range`);
          if (field === "start") {
            const start = Math.max(0, cue.start_ms + delta);
            if (start >= cue.end_ms) throw new Error(`cue end ${cue.end_ms}ms is not after start ${start}ms`);
            cue.start_ms = start;
          } else if (field === "end") {
            const end = Math.max(0, cue.end_ms + delta);
            if (end <= cue.start_ms) throw new Error(`cue end ${end}ms is not after start ${cue.start_ms}ms`);
            cue.end_ms = end;
          } else {
            throw new Error("field must be start or end");
          }
          doc.commit(next);
          return doc.snapshot();
        }
        case "document_split": {
          const doc = this.doc();
          const position = num(args, "cue");
          const atMs = num(args, "atMs");
          const textByte = args["textByte"];
          const old = doc.cueAt(position);
          if (atMs <= old.start_ms || atMs >= old.end_ms) {
            throw new Error(`cue end ${atMs}ms is not after start ${old.start_ms}ms`);
          }
          let firstText = old.text;
          let secondText = "";
          if (typeof textByte === "number") {
            const bytes = new TextEncoder().encode(old.text);
            if (textByte > bytes.length) {
              throw new Error("invalid cue: split point is not on a character boundary");
            }
            const decoder = new TextDecoder("utf-8", { fatal: true });
            try {
              firstText = decoder.decode(bytes.slice(0, textByte)).trimEnd();
              secondText = decoder.decode(bytes.slice(textByte)).trimStart();
            } catch {
              throw new Error("invalid cue: split point is not on a character boundary");
            }
          }
          const next = cloneCues(doc.cues);
          next.splice(
            position,
            1,
            { index: old.index, start_ms: old.start_ms, end_ms: atMs, text: firstText },
            { index: old.index + 1, start_ms: atMs, end_ms: old.end_ms, text: secondText }
          );
          renumber(next);
          doc.commit(next);
          return doc.snapshot();
        }
        case "document_merge_next": {
          const doc = this.doc();
          const position = num(args, "cue");
          const first = doc.cueAt(position);
          const second = doc.cues[position + 1];
          if (second === void 0) {
            throw new Error(`invalid cue: cue ${position + 1} is out of range`);
          }
          const text = first.text === "" ? second.text : second.text === "" ? first.text : `${first.text}
${second.text}`;
          const next = cloneCues(doc.cues);
          next.splice(position, 2, {
            index: first.index,
            start_ms: Math.min(first.start_ms, second.start_ms),
            end_ms: Math.max(first.end_ms, second.end_ms),
            text
          });
          renumber(next);
          doc.commit(next);
          return doc.snapshot();
        }
        case "document_delete": {
          const doc = this.doc();
          const position = num(args, "cue");
          doc.cueAt(position);
          const next = cloneCues(doc.cues);
          next.splice(position, 1);
          renumber(next);
          doc.commit(next);
          return doc.snapshot();
        }
        case "document_add_at": {
          const doc = this.doc();
          const playhead = num(args, "playheadMs");
          let position = doc.cues.findIndex((cue) => cue.start_ms > playhead);
          if (position < 0) position = doc.cues.length;
          let end = playhead + 2e3;
          const following = doc.cues[position];
          if (following !== void 0 && following.start_ms > playhead && following.start_ms < end) {
            end = following.start_ms;
          }
          if (end <= playhead) end = playhead + 1;
          const next = cloneCues(doc.cues);
          next.splice(position, 0, { index: 0, start_ms: playhead, end_ms: end, text: "" });
          renumber(next);
          doc.commit(next);
          return doc.snapshot();
        }
        case "document_shift_all": {
          const doc = this.doc();
          const delta = num(args, "deltaMs");
          const next = cloneCues(doc.cues);
          for (const cue of next) {
            const applied = Math.max(delta, -cue.start_ms);
            cue.start_ms += applied;
            cue.end_ms += applied;
          }
          doc.commit(next);
          return doc.snapshot();
        }
        default:
          throw new Error(`unknown command ${name}`);
      }
    }
    async transcribe(args) {
      const language = args["language"];
      this.cancelled = false;
      for (const percent of [0, 50, 100]) {
        if (this.cancelled) throw new Error("cancelled");
        this.progressHandler?.(percent);
        await Promise.resolve();
      }
      if (this.cancelled) throw new Error("cancelled");
      if (language === "bn") {
        return [
          { start_ms: 0, end_ms: 1800, text: "ami banglay kotha boli" },
          { start_ms: 2e3, end_ms: 3800, text: "eta ekta porikkha" }
        ];
      }
      if (language === "ar") {
        return [
          { start_ms: 0, end_ms: 1800, text: "\u0623\u0646\u0627 \u0623\u062A\u062D\u062F\u062B \u0627\u0644\u0639\u0631\u0628\u064A\u0629" },
          { start_ms: 2e3, end_ms: 3800, text: "\u0647\u0630\u0627 \u0627\u062E\u062A\u0628\u0627\u0631" }
        ];
      }
      return [
        { start_ms: 0, end_ms: 1800, text: "preview transcript one" },
        { start_ms: 2e3, end_ms: 3800, text: "preview transcript two" }
      ];
    }
  };

  // ui/src/transcribe.ts
  var BANGLA_LATIN_BANNER = "This model wrote Bangla in Latin letters. Try a larger model.";
  function latinWordShare(segments) {
    let latin = 0;
    let total = 0;
    for (const segment of segments) {
      for (const word of segment.text.split(/\s+/)) {
        if (word === "") continue;
        const hasLatin = /[A-Za-z]/.test(word);
        const hasBangla = /[\u0980-\u09ff]/.test(word);
        const hasArabic = /[\u0600-\u06ff]/.test(word);
        if (!hasLatin && !hasBangla && !hasArabic) continue;
        total += 1;
        if (hasLatin && !hasBangla) latin += 1;
      }
    }
    return total === 0 ? 0 : latin / total;
  }
  function shouldShowBanglaLatinBanner(language, segments) {
    return language === "bn" && latinWordShare(segments) > 0.5;
  }
  function segmentsToSrt(segments) {
    return segments.map(
      (segment, i) => `${i + 1}
${formatMs(segment.start_ms)} --> ${formatMs(segment.end_ms)}
${segment.text}

`
    ).join("");
  }

  // ui/src/app.ts
  var TauriBackend = class {
    constructor(tauri) {
      this.tauri = tauri;
    }
    tauri;
    isMock = false;
    invoke(name, args = {}) {
      return this.tauri.core.invoke(name, args);
    }
    async onTranscribeProgress(handler) {
      await this.tauri.event.listen("transcribe-progress", (event) => {
        handler(event.payload);
      });
    }
  };
  var backend = window.__TAURI__ !== void 0 ? new TauriBackend(window.__TAURI__) : new MockBackend();
  function el(selector) {
    const found = document.querySelector(selector);
    if (found === null) throw new Error(`missing element ${selector}`);
    return found;
  }
  var SAMPLE = "1\n00:00:00,000 --> 00:00:01,500\n\u0986\u09AE\u09BF \u09AC\u09BE\u0982\u09B2\u09BE\u09AF\u09BC \u0995\u09A5\u09BE \u09AC\u09B2\u09BF\u0964\n\n2\n00:00:01,600 --> 00:00:03,200\n\u0623\u0646\u0627 \u0623\u062A\u062D\u062F\u062B \u0627\u0644\u0639\u0631\u0628\u064A\u0629.\n\n3\n00:00:03,300 --> 00:00:05,000\n\u09AE\u09BF\u09B6\u09CD\u09B0 \u09AC\u09BE\u0982\u09B2\u09BE and \u0627\u0644\u0639\u0631\u0628\u064A\u0629 line\n";
  var state = {
    format: "srt",
    dirty: false,
    can_undo: false,
    can_redo: false,
    cues: [],
    issues: []
  };
  var selected = -1;
  var playheadMs = 0;
  var mediaUrl = null;
  async function command(name, args = {}) {
    try {
      state = await backend.invoke(name, args);
      el("#sheet-error").textContent = "";
    } catch (error) {
      el("#sheet-error").textContent = error instanceof Error ? error.message : String(error);
    }
    render();
  }
  function render() {
    el("#dirty").hidden = !state.dirty;
    el("#undo").disabled = !state.can_undo;
    el("#redo").disabled = !state.can_redo;
    el("#clock").textContent = formatMs(playheadMs);
    const active = activeCueAt(state.cues, playheadMs);
    const overlay = el("#overlay");
    const activeCue = active >= 0 ? state.cues[active] : void 0;
    overlay.textContent = activeCue !== void 0 ? activeCue.text : "";
    if (activeCue !== void 0) overlay.lang = langOf(activeCue.text);
    const [from, to] = listWindow(
      state.cues.length,
      Math.max(active, selected, 0)
    );
    const list = el("#cue-list");
    list.innerHTML = "";
    for (let i = from; i < to; i += 1) {
      const cue = state.cues[i];
      if (cue === void 0) continue;
      const li = document.createElement("li");
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "cue" + (i === active ? " active" : "") + (i === selected ? " selected" : "");
      btn.dataset["cue"] = String(i);
      const when = document.createElement("span");
      when.className = "when";
      when.textContent = `${i + 1}  ${formatMs(cue.start_ms)} --> ${formatMs(cue.end_ms)}`;
      const text = document.createElement("span");
      text.className = "text";
      text.dir = "auto";
      text.lang = langOf(cue.text);
      text.textContent = cue.text === "" ? "(empty)" : cue.text;
      btn.append(when, text);
      btn.addEventListener("click", () => selectCue(i, true));
      li.append(btn);
      list.append(li);
    }
    el("#issue-count").textContent = state.issues.length > 0 ? `(${state.issues.length})` : "";
    const issues = el("#issue-list");
    issues.innerHTML = "";
    for (const item of state.issues) {
      const li = document.createElement("li");
      const code = document.createElement("span");
      code.className = "code";
      code.textContent = item.code;
      const msg = document.createElement("span");
      msg.textContent = `Cue ${item.cue + 1}: ${item.message}`;
      li.append(code, msg);
      if (item.suggestion !== null) {
        const suggestion = item.suggestion;
        const fix = document.createElement("button");
        fix.type = "button";
        fix.textContent = "Apply fix";
        fix.addEventListener("click", () => {
          void command("document_apply_suggestion", {
            cue: item.cue,
            suggestion
          });
        });
        li.append(fix);
      }
      li.addEventListener("click", () => selectCue(item.cue, true));
      issues.append(li);
    }
    if (selected >= 0 && state.cues[selected] !== void 0) fillSheet();
  }
  function fillSheet() {
    const cue = state.cues[selected];
    if (cue === void 0) return;
    el("#sheet-title").textContent = `Cue ${selected + 1}`;
    const text = el("#sheet-text");
    if (document.activeElement !== text) text.value = cue.text;
    text.lang = langOf(cue.text);
    const start = el("#sheet-start");
    if (document.activeElement !== start) start.value = formatMs(cue.start_ms);
    const end = el("#sheet-end");
    if (document.activeElement !== end) end.value = formatMs(cue.end_ms);
  }
  function selectCue(i, openSheet) {
    selected = i;
    if (openSheet) el("#edit-sheet").hidden = false;
    render();
    document.querySelector(`[data-cue="${i}"]`)?.scrollIntoView({ block: "nearest" });
  }
  var editTimer;
  el("#sheet-text").addEventListener("input", (event) => {
    window.clearTimeout(editTimer);
    const cue = selected;
    const text = event.target.value;
    editTimer = window.setTimeout(() => {
      void command("document_edit_text", { cue, text });
    }, 300);
  });
  for (const field of ["start", "end"]) {
    el(`#sheet-${field}`).addEventListener("change", (event) => {
      const cue = selected;
      const value = event.target.value;
      if (parseMs(value) === null) {
        el("#sheet-error").textContent = "Use hh:mm:ss,mmm. Nothing changed.";
        render();
        return;
      }
      void command("document_set_time", { cue, field, value });
    });
  }
  document.querySelectorAll("[data-nudge]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const [field, delta] = (btn.dataset["nudge"] ?? "").split(":");
      void command("document_nudge", {
        cue: selected,
        field: field ?? "start",
        deltaMs: Number(delta)
      });
    });
  });
  el("#sheet-split").addEventListener("click", () => {
    const text = el("#sheet-text");
    const byte = new TextEncoder().encode(
      text.value.slice(0, text.selectionStart ?? 0)
    ).length;
    void command("document_split", {
      cue: selected,
      atMs: playheadMs,
      textByte: byte
    });
  });
  el("#sheet-merge").addEventListener("click", () => {
    void command("document_merge_next", { cue: selected });
  });
  el("#sheet-delete").addEventListener("click", () => {
    const cue = selected;
    selected = -1;
    el("#edit-sheet").hidden = true;
    void command("document_delete", { cue });
  });
  el("#sheet-close").addEventListener("click", () => {
    el("#edit-sheet").hidden = true;
  });
  el("#add-cue").addEventListener("click", () => {
    void command("document_add_at", { playheadMs });
  });
  el("#shift-back").addEventListener("click", () => {
    void command("document_shift_all", { deltaMs: -100 });
  });
  el("#shift-fwd").addEventListener("click", () => {
    void command("document_shift_all", { deltaMs: 100 });
  });
  el("#undo").addEventListener("click", () => {
    void command("document_undo");
  });
  el("#redo").addEventListener("click", () => {
    void command("document_redo");
  });
  async function openSubtitles(text) {
    if (state.dirty && !window.confirm("Unsaved changes. Open another file anyway?")) {
      return;
    }
    selected = -1;
    el("#edit-sheet").hidden = true;
    await command("document_open", { text });
  }
  el("#open-subs").addEventListener("change", (event) => {
    const input = event.target;
    const file = input.files?.[0];
    if (file !== void 0) {
      void file.text().then((text) => openSubtitles(text));
    }
    input.value = "";
  });
  el("#open-media").addEventListener("change", (event) => {
    const input = event.target;
    const file = input.files?.[0];
    if (file === void 0) return;
    if (mediaUrl !== null) URL.revokeObjectURL(mediaUrl);
    mediaUrl = URL.createObjectURL(file);
    const media2 = el("#media");
    media2.src = mediaUrl;
    el("#media-note").textContent = file.name;
    media2.onerror = () => {
      el("#media-note").textContent = "This build cannot play that file. Editing still works.";
    };
    input.value = "";
  });
  var media = el("#media");
  media.addEventListener("timeupdate", () => {
    playheadMs = Math.floor(media.currentTime * 1e3);
    render();
  });
  el("#play").addEventListener("click", () => {
    if (media.paused) {
      media.play().catch(() => {
        el("#media-note").textContent = "Open a media file first, or this build cannot play it.";
      });
      el("#play").textContent = "Pause";
    } else {
      media.pause();
      el("#play").textContent = "Play";
    }
  });
  async function exportAs(format) {
    const text = await backend.invoke("document_export", { format });
    const url = URL.createObjectURL(
      new Blob([text], { type: "text/plain;charset=utf-8" })
    );
    const a = document.createElement("a");
    a.href = url;
    a.download = `likhon.${format}`;
    a.click();
    URL.revokeObjectURL(url);
    state = await backend.invoke("document_mark_saved");
    render();
  }
  el("#export-srt").addEventListener("click", () => {
    void exportAs("srt");
  });
  el("#export-vtt").addEventListener("click", () => {
    void exportAs("vtt");
  });
  window.addEventListener("beforeunload", (event) => {
    if (state.dirty) event.preventDefault();
  });
  document.addEventListener("keydown", (event) => {
    const typing = /INPUT|TEXTAREA|SELECT/.test(
      document.activeElement?.tagName ?? ""
    );
    if (event.code === "Space" && !typing) {
      event.preventDefault();
      el("#play").click();
    }
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "s") {
      event.preventDefault();
      void exportAs("srt");
    }
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "z") {
      event.preventDefault();
      el("#undo").click();
    }
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "y") {
      event.preventDefault();
      el("#redo").click();
    }
  });
  el("#about-open").addEventListener("click", () => {
    el("#about").showModal();
  });
  el("#about-close").addEventListener("click", () => {
    el("#about").close();
  });
  var transcribeMediaPath = null;
  var transcribeModelPath = null;
  async function pickFile(title, extensions) {
    const picked = await backend.invoke("plugin:dialog|open", {
      options: {
        title,
        multiple: false,
        directory: false,
        filters: [{ name: title, extensions }]
      }
    });
    return typeof picked === "string" ? picked : null;
  }
  function transcribeStatus(message) {
    el("#transcribe-status").textContent = message;
  }
  el("#transcribe-media").addEventListener("click", () => {
    void pickFile("Media file", [
      "mp4",
      "mov",
      "mkv",
      "webm",
      "mp3",
      "wav",
      "flac",
      "ogg",
      "m4a",
      "aac"
    ]).then((path) => {
      if (path !== null) {
        transcribeMediaPath = path;
        el("#transcribe-media-name").textContent = path;
      }
    });
  });
  el("#transcribe-model").addEventListener("click", () => {
    void pickFile("Whisper model file", ["bin"]).then((path) => {
      if (path !== null) {
        transcribeModelPath = path;
        el("#transcribe-model-name").textContent = path;
      }
    });
  });
  el("#transcribe-cancel").addEventListener("click", () => {
    void backend.invoke("transcribe_cancel").then(() => {
      transcribeStatus("Cancelling.");
    });
  });
  el("#transcribe-run").addEventListener("click", () => {
    void runTranscribe();
  });
  async function runTranscribe() {
    const banner = el("#transcribe-banner");
    banner.hidden = true;
    if (transcribeMediaPath === null) {
      transcribeStatus("Choose a media file first.");
      return;
    }
    if (transcribeModelPath === null) {
      transcribeStatus(
        "Choose a model file first. The model is never bundled, it downloads on first run in a later ticket."
      );
      return;
    }
    const languageValue = el("#transcribe-language").value;
    const language = languageValue === "auto" ? null : languageValue;
    const progress = el("#transcribe-progress");
    progress.value = 0;
    el("#transcribe-run").disabled = true;
    el("#transcribe-cancel").disabled = false;
    transcribeStatus(
      backend.isMock ? "Preview run. No model runs in the browser preview." : "Transcribing on this device. Nothing uploads."
    );
    try {
      const segments = await backend.invoke("transcribe", {
        filePath: transcribeMediaPath,
        language,
        modelPath: transcribeModelPath
      });
      progress.value = 100;
      if (shouldShowBanglaLatinBanner(language, segments)) {
        banner.textContent = BANGLA_LATIN_BANNER;
        banner.hidden = false;
      }
      transcribeStatus(
        backend.isMock ? `Preview done, ${segments.length} segments. Open the app build for a real run.` : `Done, ${segments.length} segments.`
      );
      await openSubtitles(segmentsToSrt(segments));
    } catch (error) {
      transcribeStatus(
        error instanceof Error ? error.message : String(error)
      );
    } finally {
      el("#transcribe-run").disabled = false;
      el("#transcribe-cancel").disabled = true;
    }
  }
  async function load() {
    await backend.onTranscribeProgress((percent) => {
      el("#transcribe-progress").value = percent;
      el("#transcribe-percent").textContent = `${percent}%`;
    });
    try {
      const info = await backend.invoke("app_info");
      el("#about-version").textContent = info.version;
      el("#about-platform").textContent = info.platform;
      const warnings = {
        windows: "Windows: unsigned build. SmartScreen may warn on first run.",
        macos: "macOS: unsigned build. Gatekeeper may block first open.",
        android: "Android: debug signed build. Allow unknown sources to install.",
        ios: "iOS: unsigned build, sideload only. Apps signed with a free Apple ID expire after 7 days."
      };
      const warning = warnings[info.platform];
      if (warning !== void 0) el("#about-warning").textContent = warning;
    } catch {
      el("#about-platform").textContent = "web preview";
    }
    await openSubtitles(SAMPLE);
  }
  void load();
})();
