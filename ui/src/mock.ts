/* Browser preview mock. It implements every command the Rust
   shell exposes, app_info, transcribe, transcribe_cancel and
   all document commands, with the same semantics as the Rust
   document. The golden file in tests/golden/commands.json is
   asserted against both this mock and Rust, so the two cannot
   drift without a test going red.
   No network calls. Transcribe returns fixed preview segments
   and says so in the status line. It never pretends a real
   model ran. */

import {
  formatMs,
  graphemeCount,
  parseMs,
  type AppInfo,
  type Backend,
  type CommandArgs,
  type Cue,
  type Issue,
  type Segment,
  type Snapshot,
} from "./types";

const MAX_UNDO = 100;
const MAX_CHARS_PER_LINE = 42;
const MAX_LINES_PER_CUE = 2;
const MAX_CHARS_PER_SECOND = 20;

function cloneCues(cues: readonly Cue[]): Cue[] {
  return cues.map((cue) => ({ ...cue }));
}

function renumber(cues: Cue[]): void {
  cues.forEach((cue, i) => {
    cue.index = i + 1;
  });
}

function parseTiming(line: string): [number, number] {
  const parts = line.split("-->");
  if (parts.length !== 2) throw new Error(`invalid cue: ${line}`);
  const start = parseMs((parts[0] ?? "").trim());
  const end = parseMs(((parts[1] ?? "").trim().split(/\s+/)[0] ?? ""));
  if (start === null || end === null) {
    throw new Error(`invalid timestamp: ${line}`);
  }
  if (end <= start) {
    throw new Error(`cue end ${end}ms is not after start ${start}ms`);
  }
  return [start, end];
}

function blocks(text: string): string[][] {
  const clean = text.replace(/^\uFEFF/, "");
  const out: string[][] = [];
  let current: string[] = [];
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

export function parseSubtitles(text: string): { format: "srt" | "vtt"; cues: Cue[] } {
  const head = text.replace(/^\uFEFF/, "");
  if (head.startsWith("WEBVTT")) {
    const cues: Cue[] = [];
    for (const block of blocks(text).slice(1)) {
      const first = block[0] ?? "";
      if (
        first === "NOTE" ||
        first.startsWith("NOTE ") ||
        first === "STYLE" ||
        first === "REGION"
      ) {
        continue;
      }
      const at = first.includes("-->") ? 0 : 1;
      const timing = block[at];
      if (timing === undefined) throw new Error("invalid cue: no timing line");
      const [start, end] = parseTiming(timing);
      cues.push({
        index: cues.length + 1,
        start_ms: start,
        end_ms: end,
        text: block.slice(at + 1).join("\n"),
      });
    }
    return { format: "vtt", cues };
  }
  const cues: Cue[] = [];
  for (const block of blocks(text)) {
    const first = block[0] ?? "";
    const isIndex = /^\d+$/.test(first.trim());
    const at = isIndex ? 1 : 0;
    const timing = block[at];
    if (timing === undefined) {
      throw new Error("invalid cue: index with no timing line");
    }
    const [start, end] = parseTiming(timing);
    cues.push({
      index: isIndex ? Number(first.trim()) : cues.length + 1,
      start_ms: start,
      end_ms: end,
      text: block.slice(at + 1).join("\n"),
    });
  }
  return { format: "srt", cues };
}

export function writeSrt(cues: readonly Cue[]): string {
  return cues
    .map(
      (cue, i) =>
        `${cue.index === 0 ? i + 1 : cue.index}\n${formatMs(cue.start_ms)} --> ${formatMs(cue.end_ms)}\n${cue.text}\n\n`,
    )
    .join("");
}

export function writeVtt(cues: readonly Cue[]): string {
  return (
    "WEBVTT\n\n" +
    cues
      .map(
        (cue) =>
          `${formatMs(cue.start_ms, ".")} --> ${formatMs(cue.end_ms, ".")}\n${cue.text}\n\n`,
      )
      .join("")
  );
}

/* The layout and spacing checks the preview can do honestly.
   The full Bangla and Arabic checks live in Rust and run in
   the app. Codes and order match Rust for these checks. */
export function mockIssues(cues: readonly Cue[]): Issue[] {
  const out: (Issue & { start: number })[] = [];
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
        start: 0,
      });
    }
    const duration = cue.end_ms - cue.start_ms;
    if (
      duration > 0 &&
      graphemeCount(text) * 1000 > MAX_CHARS_PER_SECOND * duration
    ) {
      out.push({
        cue: position,
        code: "TX06",
        severity: "warning",
        message: `cue reads faster than ${MAX_CHARS_PER_SECOND} characters per second`,
        suggestion: null,
        start: 0,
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
          start: offset,
        });
      }
      offset += line.length + 1;
    }
    for (let i = 0; i < text.length; i += 1) {
      if (text[i] !== " ") continue;
      const nextIsSpace = text[i + 1] === " ";
      const atEdge =
        i === 0 || text[i - 1] === "\n" || i + 1 >= text.length || text[i + 1] === "\n";
      if (nextIsSpace || atEdge) {
        out.push({
          cue: position,
          code: "TX03",
          severity: "warning",
          message: "extra space at a line edge or doubled space",
          suggestion: text.slice(0, i) + text.slice(i + 1),
          start: i,
        });
      }
    }
  });
  out.sort((a, b) => a.cue - b.cue || a.start - b.start || a.code.localeCompare(b.code));
  return out.map(({ start: _start, ...issue }) => issue);
}

class MockDocument {
  cues: Cue[] = [];
  format: "srt" | "vtt" = "srt";
  saved: Cue[] = [];
  undoStack: Cue[][] = [];
  redoStack: Cue[][] = [];

  snapshot(): Snapshot {
    return {
      format: this.format,
      dirty: JSON.stringify(this.cues) !== JSON.stringify(this.saved),
      can_undo: this.undoStack.length > 0,
      can_redo: this.redoStack.length > 0,
      cues: cloneCues(this.cues),
      issues: mockIssues(this.cues),
    };
  }

  commit(next: Cue[]): void {
    if (JSON.stringify(next) === JSON.stringify(this.cues)) return;
    this.undoStack.push(cloneCues(this.cues));
    if (this.undoStack.length > MAX_UNDO) this.undoStack.shift();
    this.redoStack = [];
    this.cues = next;
  }

  open(text: string): Snapshot {
    const parsed = parseSubtitles(text);
    this.format = parsed.format;
    this.cues = parsed.cues;
    this.saved = cloneCues(parsed.cues);
    this.undoStack = [];
    this.redoStack = [];
    return this.snapshot();
  }

  cueAt(position: number): Cue {
    const cue = this.cues[position];
    if (cue === undefined) throw new Error(`invalid cue: cue ${position} is out of range`);
    return cue;
  }
}

function num(args: CommandArgs, key: string): number {
  const value = args[key];
  if (typeof value !== "number") throw new Error(`arg ${key} must be a number`);
  return value;
}

function str(args: CommandArgs, key: string): string {
  const value = args[key];
  if (typeof value !== "string") throw new Error(`arg ${key} must be text`);
  return value;
}

export class MockBackend implements Backend {
  readonly isMock = true;
  private document = new MockDocument();
  private opened = false;
  private cancelled = false;
  private progressHandler: ((percent: number) => void) | null = null;
  /* Paths the mock dialog hands back, in order. Tests set
     these. The page falls back to a file input in a browser. */
  dialogPaths: (string | null)[] = [];

  async onTranscribeProgress(
    handler: (percent: number) => void,
  ): Promise<void> {
    this.progressHandler = handler;
  }

  private doc(): MockDocument {
    if (!this.opened) throw new Error("no document open");
    return this.document;
  }

  async invoke<T>(name: string, args: CommandArgs = {}): Promise<T> {
    const result = await this.dispatch(name, args);
    return result as T;
  }

  private async dispatch(name: string, args: CommandArgs): Promise<unknown> {
    switch (name) {
      case "app_info": {
        const info: AppInfo = {
          name: "Likhon",
          version: "0.1.0",
          platform: "web preview",
          core_cues: 0,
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
        if (previous !== undefined) {
          doc.redoStack.push(cloneCues(doc.cues));
          doc.cues = previous;
        }
        return doc.snapshot();
      }
      case "document_redo": {
        const doc = this.doc();
        const next = doc.redoStack.pop();
        if (next !== undefined) {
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
        if (cue !== undefined) cue.text = str(args, "text");
        doc.commit(next);
        return doc.snapshot();
      }
      case "document_apply_suggestion": {
        const doc = this.doc();
        const position = num(args, "cue");
        doc.cueAt(position);
        const next = cloneCues(doc.cues);
        const cue = next[position];
        if (cue !== undefined) cue.text = str(args, "suggestion");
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
        if (cue === undefined) throw new Error(`invalid cue: cue ${position} is out of range`);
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
        if (cue === undefined) throw new Error(`invalid cue: cue ${position} is out of range`);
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
          { index: old.index + 1, start_ms: atMs, end_ms: old.end_ms, text: secondText },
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
        if (second === undefined) {
          throw new Error(`invalid cue: cue ${position + 1} is out of range`);
        }
        const text =
          first.text === ""
            ? second.text
            : second.text === ""
              ? first.text
              : `${first.text}\n${second.text}`;
        const next = cloneCues(doc.cues);
        next.splice(position, 2, {
          index: first.index,
          start_ms: Math.min(first.start_ms, second.start_ms),
          end_ms: Math.max(first.end_ms, second.end_ms),
          text,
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
        let end = playhead + 2000;
        const following = doc.cues[position];
        if (following !== undefined && following.start_ms > playhead && following.start_ms < end) {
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

  private async transcribe(args: CommandArgs): Promise<Segment[]> {
    const language = args["language"];
    this.cancelled = false;
    for (const percent of [0, 50, 100]) {
      if (this.cancelled) throw new Error("cancelled");
      this.progressHandler?.(percent);
      await Promise.resolve();
    }
    if (this.cancelled) throw new Error("cancelled");
    /* Preview segments only. Bangla comes back in Latin
       letters on purpose, the same failure the tiny model
       showed in CI, so the banner flow can be seen and
       tested in the preview. */
    if (language === "bn") {
      return [
        { start_ms: 0, end_ms: 1800, text: "ami banglay kotha boli" },
        { start_ms: 2000, end_ms: 3800, text: "eta ekta porikkha" },
      ];
    }
    if (language === "ar") {
      return [
        { start_ms: 0, end_ms: 1800, text: "أنا أتحدث العربية" },
        { start_ms: 2000, end_ms: 3800, text: "هذا اختبار" },
      ];
    }
    return [
      { start_ms: 0, end_ms: 1800, text: "preview transcript one" },
      { start_ms: 2000, end_ms: 3800, text: "preview transcript two" },
    ];
  }
}
