import { describe, expect, it } from "vitest";

import golden from "../../tests/golden/commands.json";
import { MockBackend, parseSubtitles, writeSrt, writeVtt } from "../src/mock";
import {
  BANGLA_LATIN_BANNER,
  latinWordShare,
  segmentsToSrt,
  shouldShowBanglaLatinBanner,
} from "../src/transcribe";
import {
  activeCueAt,
  formatMs,
  graphemeCount,
  langOf,
  listWindow,
  parseMs,
  type Segment,
  type Snapshot,
} from "../src/types";

interface GoldenStep {
  command: string;
  args: Record<string, unknown>;
  expect_error?: boolean;
}

describe("golden command cases, same file as Rust", () => {
  it("holds at least 10 cases", () => {
    expect(golden.cases.length).toBeGreaterThanOrEqual(10);
  });

  for (const goldenCase of golden.cases) {
    it(goldenCase.name, async () => {
      const mock = new MockBackend();
      let snapshot = await mock.invoke<Snapshot>("document_open", {
        text: goldenCase.open,
      });
      let exported: string | undefined;
      for (const step of goldenCase.steps as GoldenStep[]) {
        if (step.expect_error === true) {
          await expect(
            mock.invoke(step.command, step.args),
          ).rejects.toThrow();
        } else if (step.command === "document_export") {
          exported = await mock.invoke<string>(step.command, step.args);
        } else {
          snapshot = await mock.invoke<Snapshot>(step.command, step.args);
        }
      }
      expect(snapshot.cues).toEqual(goldenCase.expect.cues);
      expect(snapshot.dirty).toBe(goldenCase.expect.dirty);
      expect(snapshot.can_undo).toBe(goldenCase.expect.can_undo);
      expect(snapshot.can_redo).toBe(goldenCase.expect.can_redo);
      expect(snapshot.issues.map((issue) => issue.code)).toEqual(
        goldenCase.expect.issue_codes,
      );
      if ("export" in goldenCase.expect) {
        expect(exported).toBe(goldenCase.expect.export);
      }
    });
  }
});

describe("mock covers every command", () => {
  it("app_info answers", async () => {
    const mock = new MockBackend();
    const info = await mock.invoke<{ platform: string }>("app_info");
    expect(info.platform).toBe("web preview");
  });

  it("dialog open hands back queued paths then null", async () => {
    const mock = new MockBackend();
    mock.dialogPaths = ["/tmp/model.bin"];
    await expect(mock.invoke("plugin:dialog|open")).resolves.toBe(
      "/tmp/model.bin",
    );
    await expect(mock.invoke("plugin:dialog|open")).resolves.toBeNull();
  });

  it("unknown command errors", async () => {
    const mock = new MockBackend();
    await expect(mock.invoke("nope")).rejects.toThrow("unknown command");
  });

  it("document commands error before open", async () => {
    const mock = new MockBackend();
    await expect(mock.invoke("document_undo")).rejects.toThrow(
      "no document open",
    );
  });

  it("split and merge and add work in the preview", async () => {
    const mock = new MockBackend();
    await mock.invoke("document_open", {
      text: "1\n00:00:00,000 --> 00:00:02,000\nhello world\n",
    });
    let snapshot = await mock.invoke<Snapshot>("document_split", {
      cue: 0,
      atMs: 1000,
      textByte: 5,
    });
    expect(snapshot.cues.map((cue) => cue.text)).toEqual(["hello", "world"]);
    snapshot = await mock.invoke<Snapshot>("document_merge_next", { cue: 0 });
    expect(snapshot.cues).toHaveLength(1);
    snapshot = await mock.invoke<Snapshot>("document_add_at", {
      playheadMs: 3000,
    });
    expect(snapshot.cues).toHaveLength(2);
    expect(snapshot.cues[1]?.start_ms).toBe(3000);
  });

  it("undo depth holds at least 50 steps", async () => {
    const mock = new MockBackend();
    await mock.invoke("document_open", {
      text: "1\n00:00:00,000 --> 00:00:02,000\nstart\n",
    });
    for (let i = 0; i < 60; i += 1) {
      await mock.invoke("document_edit_text", { cue: 0, text: `edit ${i}` });
    }
    for (let i = 0; i < 50; i += 1) {
      const snapshot = await mock.invoke<Snapshot>("document_undo");
      expect(snapshot.can_undo || i === 49).toBe(true);
    }
  });
});

describe("transcribe wiring", () => {
  const latin: Segment[] = [
    { start_ms: 0, end_ms: 1000, text: "ami banglay kotha boli" },
  ];
  const bangla: Segment[] = [
    { start_ms: 0, end_ms: 1000, text: "আমি বাংলায় কথা বলি।" },
  ];

  it("banner shows after forced Bangla in Latin letters", () => {
    expect(shouldShowBanglaLatinBanner("bn", latin)).toBe(true);
    expect(BANGLA_LATIN_BANNER).toBe(
      "This model wrote Bangla in Latin letters. Try a larger model.",
    );
  });

  it("banner stays hidden for real Bangla script", () => {
    expect(shouldShowBanglaLatinBanner("bn", bangla)).toBe(false);
  });

  it("banner stays hidden when language was not forced Bangla", () => {
    expect(shouldShowBanglaLatinBanner(null, latin)).toBe(false);
    expect(shouldShowBanglaLatinBanner("en", latin)).toBe(false);
    expect(shouldShowBanglaLatinBanner("ar", latin)).toBe(false);
  });

  it("half Latin words exactly does not show the banner", () => {
    const mixed: Segment[] = [
      { start_ms: 0, end_ms: 1000, text: "ami আমি boli বলি" },
    ];
    expect(latinWordShare(mixed)).toBe(0.5);
    expect(shouldShowBanglaLatinBanner("bn", mixed)).toBe(false);
  });

  it("numbers do not count as words either way", () => {
    const numbered: Segment[] = [
      { start_ms: 0, end_ms: 1000, text: "আমি 123 বলি।" },
    ];
    expect(latinWordShare(numbered)).toBe(0);
  });

  it("mock transcribe reports progress and returns preview segments", async () => {
    const mock = new MockBackend();
    const seen: number[] = [];
    await mock.onTranscribeProgress((percent) => seen.push(percent));
    const segments = await mock.invoke<Segment[]>("transcribe", {
      filePath: "/tmp/clip.mp3",
      language: "bn",
      modelPath: "/tmp/model.bin",
    });
    expect(seen).toEqual([0, 50, 100]);
    expect(shouldShowBanglaLatinBanner("bn", segments)).toBe(true);
  });

  it("mock transcribe cancel stops the run", async () => {
    const mock = new MockBackend();
    await mock.onTranscribeProgress((percent) => {
      if (percent === 50) void mock.invoke("transcribe_cancel");
    });
    await expect(
      mock.invoke("transcribe", {
        filePath: "/tmp/clip.mp3",
        language: "en",
        modelPath: "/tmp/model.bin",
      }),
    ).rejects.toThrow("cancelled");
  });

  it("segments become an SRT document", () => {
    expect(segmentsToSrt(bangla)).toContain("আমি বাংলায় কথা বলি।");
    expect(segmentsToSrt(bangla)).toContain(
      "00:00:00,000 --> 00:00:01,000",
    );
  });
});

describe("page helpers", () => {
  it("formatMs and parseMs round trip", () => {
    expect(formatMs(3661250)).toBe("01:01:01,250");
    expect(formatMs(1500, ".")).toBe("00:00:01.500");
    expect(parseMs("01:01:01,250")).toBe(3661250);
    expect(parseMs("00:99:00,000")).toBeNull();
    expect(parseMs("nonsense")).toBeNull();
  });

  it("langOf spots Bangla and Arabic", () => {
    expect(langOf("আমি")).toBe("bn");
    expect(langOf("السلام")).toBe("ar");
    expect(langOf("hello")).toBe("en");
  });

  it("activeCueAt finds the playing cue", () => {
    const cues = [
      { index: 1, start_ms: 0, end_ms: 1000, text: "a" },
      { index: 2, start_ms: 2000, end_ms: 3000, text: "b" },
    ];
    expect(activeCueAt(cues, 500)).toBe(0);
    expect(activeCueAt(cues, 1500)).toBe(-1);
    expect(activeCueAt(cues, 2000)).toBe(1);
  });

  it("listWindow keeps a 10,000 cue list bounded", () => {
    expect(listWindow(10000, 5000)).toEqual([4940, 5060]);
    expect(listWindow(3, 0)).toEqual([0, 3]);
    expect(listWindow(10000, 9999)).toEqual([9880, 10000]);
  });

  it("graphemeCount counts a Bangla conjunct as one", () => {
    expect(graphemeCount("ক্ষি")).toBe(1);
    expect(graphemeCount("hello")).toBe(5);
  });

  it("SRT and VTT writers keep Bangla and Arabic byte for byte", () => {
    const text =
      "1\n00:00:00,000 --> 00:00:01,500\nক্‍ষি আমি।\n\n2\n00:00:01,600 --> 00:00:03,200\nالسلام 123 hello‏\n";
    const parsed = parseSubtitles(text);
    expect(writeSrt(parsed.cues)).toBe(text.replace(/\n$/, "\n\n").replace("\n\n\n", "\n\n"));
    const back = parseSubtitles(writeVtt(parsed.cues));
    expect(back.cues.map((cue) => cue.text)).toEqual(
      parsed.cues.map((cue) => cue.text),
    );
  });
});
