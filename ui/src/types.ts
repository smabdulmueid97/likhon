/* Shared shapes between the page, the Tauri commands and the
   browser preview mock. Field names match the Rust snapshot
   exactly, so the golden file can assert both sides. */

export interface Cue {
  index: number;
  start_ms: number;
  end_ms: number;
  text: string;
}

export interface Issue {
  cue: number;
  code: string;
  severity: "warning" | "error";
  message: string;
  suggestion: string | null;
}

export interface Snapshot {
  format: "srt" | "vtt";
  dirty: boolean;
  can_undo: boolean;
  can_redo: boolean;
  cues: Cue[];
  issues: Issue[];
}

export interface AppInfo {
  name: string;
  version: string;
  platform: string;
  core_cues: number;
}

export interface Segment {
  start_ms: number;
  end_ms: number;
  text: string;
}

export type CommandArgs = Record<string, unknown>;

/* One backend the page talks to. In the app this wraps the
   Tauri invoke bridge and the transcribe progress event. In a
   plain browser it is the mock, which implements every
   command the Rust shell exposes. */
export interface Backend {
  readonly isMock: boolean;
  invoke<T>(name: string, args?: CommandArgs): Promise<T>;
  onTranscribeProgress(handler: (percent: number) => void): Promise<void>;
}

export function formatMs(ms: number, sep: "," | "." = ","): string {
  const h = Math.floor(ms / 3600000);
  const m = Math.floor(ms / 60000) % 60;
  const s = Math.floor(ms / 1000) % 60;
  const milli = Math.floor(ms % 1000);
  const pad = (n: number, w = 2): string => String(n).padStart(w, "0");
  return `${pad(h)}:${pad(m)}:${pad(s)}${sep}${pad(milli, 3)}`;
}

export function parseMs(value: string): number | null {
  const match = /^(\d+):(\d{2}):(\d{2})[,.](\d{3})$/.exec(value.trim());
  if (!match) return null;
  const h = Number(match[1]);
  const m = Number(match[2]);
  const s = Number(match[3]);
  const milli = Number(match[4]);
  if (m >= 60 || s >= 60) return null;
  return ((h * 60 + m) * 60 + s) * 1000 + milli;
}

export function langOf(text: string): "bn" | "ar" | "en" {
  if (/[\u0980-\u09ff]/.test(text)) return "bn";
  if (/[\u0600-\u06ff]/.test(text)) return "ar";
  return "en";
}

export function activeCueAt(cues: readonly Cue[], ms: number): number {
  return cues.findIndex((cue) => cue.start_ms <= ms && ms < cue.end_ms);
}

/* Window of rows to render around the active cue, so a 10,000
   cue list stays fast. Returns [start, end) row positions. */
export function listWindow(
  total: number,
  centre: number,
  size = 120,
): [number, number] {
  if (total <= size) return [0, total];
  const start = Math.max(
    0,
    Math.min(centre - Math.floor(size / 2), total - size),
  );
  return [start, start + size];
}

export function graphemeCount(text: string): number {
  const segmenter = new Intl.Segmenter(undefined, {
    granularity: "grapheme",
  });
  let count = 0;
  for (const _part of segmenter.segment(text)) count += 1;
  return count;
}
