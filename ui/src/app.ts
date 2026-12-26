/* Likhon editor page, TypeScript strict.
   The document lives in Rust through Tauri commands. In a
   plain browser preview the mock implements every command,
   so split, merge and add work there too. The golden file
   keeps the mock honest against Rust.
   No network calls are made from this page. */

import { MockBackend } from "./mock";
import {
  BANGLA_LATIN_BANNER,
  segmentsToSrt,
  shouldShowBanglaLatinBanner,
} from "./transcribe";
import {
  activeCueAt,
  formatMs,
  langOf,
  listWindow,
  parseMs,
  type AppInfo,
  type Backend,
  type CommandArgs,
  type Segment,
  type Snapshot,
} from "./types";

interface TauriGlobal {
  core: {
    invoke<T>(name: string, args?: CommandArgs): Promise<T>;
  };
  event: {
    listen<T>(
      name: string,
      handler: (event: { payload: T }) => void,
    ): Promise<unknown>;
  };
}

declare global {
  interface Window {
    __TAURI__?: TauriGlobal;
  }
}

class TauriBackend implements Backend {
  readonly isMock = false;
  constructor(private readonly tauri: TauriGlobal) {}
  invoke<T>(name: string, args: CommandArgs = {}): Promise<T> {
    return this.tauri.core.invoke<T>(name, args);
  }
  async onTranscribeProgress(
    handler: (percent: number) => void,
  ): Promise<void> {
    await this.tauri.event.listen<number>("transcribe-progress", (event) => {
      handler(event.payload);
    });
  }
}

const backend: Backend =
  window.__TAURI__ !== undefined
    ? new TauriBackend(window.__TAURI__)
    : new MockBackend();

function el<T extends HTMLElement>(selector: string): T {
  const found = document.querySelector<T>(selector);
  if (found === null) throw new Error(`missing element ${selector}`);
  return found;
}

const SAMPLE =
  "1\n00:00:00,000 --> 00:00:01,500\nআমি বাংলায় কথা বলি।\n\n2\n00:00:01,600 --> 00:00:03,200\nأنا أتحدث العربية.\n\n3\n00:00:03,300 --> 00:00:05,000\nমিশ্র বাংলা and العربية line\n";

let state: Snapshot = {
  format: "srt",
  dirty: false,
  can_undo: false,
  can_redo: false,
  cues: [],
  issues: [],
};
let selected = -1;
let playheadMs = 0;
let mediaUrl: string | null = null;

async function command(name: string, args: CommandArgs = {}): Promise<void> {
  try {
    state = await backend.invoke<Snapshot>(name, args);
    el("#sheet-error").textContent = "";
  } catch (error) {
    el("#sheet-error").textContent =
      error instanceof Error ? error.message : String(error);
  }
  render();
}

function render(): void {
  el("#dirty").hidden = !state.dirty;
  el<HTMLButtonElement>("#undo").disabled = !state.can_undo;
  el<HTMLButtonElement>("#redo").disabled = !state.can_redo;
  el("#clock").textContent = formatMs(playheadMs);
  const active = activeCueAt(state.cues, playheadMs);
  const overlay = el("#overlay");
  const activeCue = active >= 0 ? state.cues[active] : undefined;
  overlay.textContent = activeCue !== undefined ? activeCue.text : "";
  if (activeCue !== undefined) overlay.lang = langOf(activeCue.text);
  const [from, to] = listWindow(
    state.cues.length,
    Math.max(active, selected, 0),
  );
  const list = el("#cue-list");
  list.innerHTML = "";
  for (let i = from; i < to; i += 1) {
    const cue = state.cues[i];
    if (cue === undefined) continue;
    const li = document.createElement("li");
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className =
      "cue" + (i === active ? " active" : "") + (i === selected ? " selected" : "");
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
  el("#issue-count").textContent =
    state.issues.length > 0 ? `(${state.issues.length})` : "";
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
          suggestion,
        });
      });
      li.append(fix);
    }
    li.addEventListener("click", () => selectCue(item.cue, true));
    issues.append(li);
  }
  if (selected >= 0 && state.cues[selected] !== undefined) fillSheet();
}

function fillSheet(): void {
  const cue = state.cues[selected];
  if (cue === undefined) return;
  el("#sheet-title").textContent = `Cue ${selected + 1}`;
  const text = el<HTMLTextAreaElement>("#sheet-text");
  if (document.activeElement !== text) text.value = cue.text;
  text.lang = langOf(cue.text);
  const start = el<HTMLInputElement>("#sheet-start");
  if (document.activeElement !== start) start.value = formatMs(cue.start_ms);
  const end = el<HTMLInputElement>("#sheet-end");
  if (document.activeElement !== end) end.value = formatMs(cue.end_ms);
}

function selectCue(i: number, openSheet: boolean): void {
  selected = i;
  if (openSheet) el("#edit-sheet").hidden = false;
  render();
  document
    .querySelector(`[data-cue="${i}"]`)
    ?.scrollIntoView({ block: "nearest" });
}

let editTimer: number | undefined;
el<HTMLTextAreaElement>("#sheet-text").addEventListener("input", (event) => {
  window.clearTimeout(editTimer);
  const cue = selected;
  const text = (event.target as HTMLTextAreaElement).value;
  editTimer = window.setTimeout(() => {
    void command("document_edit_text", { cue, text });
  }, 300);
});
for (const field of ["start", "end"] as const) {
  el<HTMLInputElement>(`#sheet-${field}`).addEventListener("change", (event) => {
    const cue = selected;
    const value = (event.target as HTMLInputElement).value;
    if (parseMs(value) === null) {
      el("#sheet-error").textContent = "Use hh:mm:ss,mmm. Nothing changed.";
      render();
      return;
    }
    void command("document_set_time", { cue, field, value });
  });
}
document.querySelectorAll<HTMLButtonElement>("[data-nudge]").forEach((btn) => {
  btn.addEventListener("click", () => {
    const [field, delta] = (btn.dataset["nudge"] ?? "").split(":");
    void command("document_nudge", {
      cue: selected,
      field: field ?? "start",
      deltaMs: Number(delta),
    });
  });
});
el("#sheet-split").addEventListener("click", () => {
  const text = el<HTMLTextAreaElement>("#sheet-text");
  const byte = new TextEncoder().encode(
    text.value.slice(0, text.selectionStart ?? 0),
  ).length;
  void command("document_split", {
    cue: selected,
    atMs: playheadMs,
    textByte: byte,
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

async function openSubtitles(text: string): Promise<void> {
  if (state.dirty && !window.confirm("Unsaved changes. Open another file anyway?")) {
    return;
  }
  selected = -1;
  el("#edit-sheet").hidden = true;
  await command("document_open", { text });
}
el<HTMLInputElement>("#open-subs").addEventListener("change", (event) => {
  const input = event.target as HTMLInputElement;
  const file = input.files?.[0];
  if (file !== undefined) {
    void file.text().then((text) => openSubtitles(text));
  }
  input.value = "";
});
el<HTMLInputElement>("#open-media").addEventListener("change", (event) => {
  const input = event.target as HTMLInputElement;
  const file = input.files?.[0];
  if (file === undefined) return;
  if (mediaUrl !== null) URL.revokeObjectURL(mediaUrl);
  mediaUrl = URL.createObjectURL(file);
  const media = el<HTMLVideoElement>("#media");
  media.src = mediaUrl;
  el("#media-note").textContent = file.name;
  media.onerror = () => {
    el("#media-note").textContent =
      "This build cannot play that file. Editing still works.";
  };
  input.value = "";
});
const media = el<HTMLVideoElement>("#media");
media.addEventListener("timeupdate", () => {
  playheadMs = Math.floor(media.currentTime * 1000);
  render();
});
el("#play").addEventListener("click", () => {
  if (media.paused) {
    media.play().catch(() => {
      el("#media-note").textContent =
        "Open a media file first, or this build cannot play it.";
    });
    el("#play").textContent = "Pause";
  } else {
    media.pause();
    el("#play").textContent = "Play";
  }
});

async function exportAs(format: "srt" | "vtt"): Promise<void> {
  const text = await backend.invoke<string>("document_export", { format });
  const url = URL.createObjectURL(
    new Blob([text], { type: "text/plain;charset=utf-8" }),
  );
  const a = document.createElement("a");
  a.href = url;
  a.download = `likhon.${format}`;
  a.click();
  URL.revokeObjectURL(url);
  state = await backend.invoke<Snapshot>("document_mark_saved");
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
    document.activeElement?.tagName ?? "",
  );
  if (event.code === "Space" && !typing) {
    event.preventDefault();
    el<HTMLButtonElement>("#play").click();
  }
  if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "s") {
    event.preventDefault();
    void exportAs("srt");
  }
  if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "z") {
    event.preventDefault();
    el<HTMLButtonElement>("#undo").click();
  }
  if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "y") {
    event.preventDefault();
    el<HTMLButtonElement>("#redo").click();
  }
});
el<HTMLDialogElement>("#about-open").addEventListener("click", () => {
  el<HTMLDialogElement>("#about").showModal();
});
el("#about-close").addEventListener("click", () => {
  el<HTMLDialogElement>("#about").close();
});

/* Transcribe panel. Media and model paths come from the
   system file dialog in the app. In the browser preview the
   dialog command is mocked and the run returns preview
   segments, labelled as preview in the status line. */
let transcribeMediaPath: string | null = null;
let transcribeModelPath: string | null = null;

async function pickFile(
  title: string,
  extensions: string[],
): Promise<string | null> {
  const picked = await backend.invoke<string | null>("plugin:dialog|open", {
    options: {
      title,
      multiple: false,
      directory: false,
      filters: [{ name: title, extensions }],
    },
  });
  return typeof picked === "string" ? picked : null;
}

function transcribeStatus(message: string): void {
  el("#transcribe-status").textContent = message;
}

el("#transcribe-media").addEventListener("click", () => {
  void pickFile("Media file", [
    "mp4", "mov", "mkv", "webm", "mp3", "wav", "flac", "ogg", "m4a", "aac",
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

async function runTranscribe(): Promise<void> {
  const banner = el("#transcribe-banner");
  banner.hidden = true;
  if (transcribeMediaPath === null) {
    transcribeStatus("Choose a media file first.");
    return;
  }
  if (transcribeModelPath === null) {
    transcribeStatus(
      "Choose a model file first. The model is never bundled, it downloads on first run in a later ticket.",
    );
    return;
  }
  const languageValue = el<HTMLSelectElement>("#transcribe-language").value;
  const language = languageValue === "auto" ? null : languageValue;
  const progress = el<HTMLProgressElement>("#transcribe-progress");
  progress.value = 0;
  el<HTMLButtonElement>("#transcribe-run").disabled = true;
  el<HTMLButtonElement>("#transcribe-cancel").disabled = false;
  transcribeStatus(
    backend.isMock
      ? "Preview run. No model runs in the browser preview."
      : "Transcribing on this device. Nothing uploads.",
  );
  try {
    const segments = await backend.invoke<Segment[]>("transcribe", {
      filePath: transcribeMediaPath,
      language,
      modelPath: transcribeModelPath,
    });
    progress.value = 100;
    if (shouldShowBanglaLatinBanner(language, segments)) {
      banner.textContent = BANGLA_LATIN_BANNER;
      banner.hidden = false;
    }
    transcribeStatus(
      backend.isMock
        ? `Preview done, ${segments.length} segments. Open the app build for a real run.`
        : `Done, ${segments.length} segments.`,
    );
    await openSubtitles(segmentsToSrt(segments));
  } catch (error) {
    transcribeStatus(
      error instanceof Error ? error.message : String(error),
    );
  } finally {
    el<HTMLButtonElement>("#transcribe-run").disabled = false;
    el<HTMLButtonElement>("#transcribe-cancel").disabled = true;
  }
}

async function load(): Promise<void> {
  await backend.onTranscribeProgress((percent) => {
    el<HTMLProgressElement>("#transcribe-progress").value = percent;
    el("#transcribe-percent").textContent = `${percent}%`;
  });
  try {
    const info = await backend.invoke<AppInfo>("app_info");
    el("#about-version").textContent = info.version;
    el("#about-platform").textContent = info.platform;
    const warnings: Record<string, string> = {
      windows: "Windows: unsigned build. SmartScreen may warn on first run.",
      macos: "macOS: unsigned build. Gatekeeper may block first open.",
      android: "Android: debug signed build. Allow unknown sources to install.",
      ios: "iOS: unsigned build, sideload only. Apps signed with a free Apple ID expire after 7 days.",
    };
    const warning = warnings[info.platform];
    if (warning !== undefined) el("#about-warning").textContent = warning;
  } catch {
    el("#about-platform").textContent = "web preview";
  }
  await openSubtitles(SAMPLE);
}
void load();
