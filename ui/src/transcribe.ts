/* Transcribe wiring helpers. The banner rule and the segment
   to document conversion live here so Vitest can cover them
   without a DOM. */

import { formatMs, type Segment } from "./types";

export const BANGLA_LATIN_BANNER =
  "This model wrote Bangla in Latin letters. Try a larger model.";

/* Share of words written in Latin letters, 0 to 1. A word
   counts when it holds a Latin letter. Words with no letters
   at all, numbers and punctuation, do not count either way. */
export function latinWordShare(segments: readonly Segment[]): number {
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

/* After a forced Bangla run, more than half the words in
   Latin letters means the model wrote Bangla in Latin
   letters, the BN01 failure from the text checker. Show the
   banner. Half exactly does not show it. */
export function shouldShowBanglaLatinBanner(
  language: string | null,
  segments: readonly Segment[],
): boolean {
  return language === "bn" && latinWordShare(segments) > 0.5;
}

export function segmentsToSrt(segments: readonly Segment[]): string {
  return segments
    .map(
      (segment, i) =>
        `${i + 1}\n${formatMs(segment.start_ms)} --> ${formatMs(segment.end_ms)}\n${segment.text}\n\n`,
    )
    .join("");
}
