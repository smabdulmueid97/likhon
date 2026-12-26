# Text checks

Every issue code the checker can report, its severity, what it
means and one example that triggers it. The issues panel shows
the code and message. The README links here.

The checker only reports. It never edits text. Where a safe fix
is known the issue carries a suggestion, and the suggestion
lands only when the user presses Apply fix.

Layout limits are options, with these defaults. Characters per
line 42, lines per cue 2, characters per second 20. Character
counts are grapheme clusters, so a Bangla conjunct counts as
one. A caller may pass other limits through CheckOptions.

## General, TX

| Code | Severity | Meaning | Example |
| --- | --- | --- | --- |
| TX01 | error | Replacement character. Some text was lost when the file was decoded. | `ক�` |
| TX02 | error | Control character inside subtitle text. Newline and tab are allowed. | `ক` then a bell character then `খ` |
| TX03 | warning | Extra space at a line edge, or a doubled space. Suggestion removes one space. | `আমি  বলি` |
| TX04 | warning | Line longer than the characters per line limit, 42 by default. | A 43 character line |
| TX05 | warning | Cue has more lines than the lines per cue limit, 2 by default. | Three lines in one cue |
| TX06 | warning | Cue reads faster than the characters per second limit, 20 by default. | 33 characters in half a second |

## Bangla, BN

Bangla checks run when Bangla letters are present. The forced
Bangla check also runs on Latin text, which is how a Bangla
transcript written in Latin letters gets flagged.

| Code | Severity | Meaning | Example |
| --- | --- | --- | --- |
| BN01 | warning | Latin letters where Bangla text was expected. Forced check only. | `ami banglay kotha boli` |
| BN02 | error | Virama at a word edge. The conjunct is broken. | `ক্` at the end of a word |
| BN03 | error | Zero width joiner or non joiner not between Bangla letters. Suggestion removes it. | `ক` then a joiner at the end |
| BN04 | error | Dependent Bangla sign with no base letter. | A vowel sign alone at the start |
| BN05 | warning | Decomposed nukta form where a precomposed letter exists. Suggestion uses the precomposed letter. | য plus nukta instead of য় |
| BN06 | warning | Space before punctuation in Bangla text. Suggestion removes the space. | `আমি বলি ।` |
| BN07 | warning | Bangla and Latin digits mixed in one number. | `সাল ২০2৬` |
| BN08 | error | Two Bangla vowel signs in a row. | `কাি` |

## Arabic, AR

Arabic checks run when Arabic letters are present. The forced
Arabic check also runs on Latin text.

| Code | Severity | Meaning | Example |
| --- | --- | --- | --- |
| AR01 | warning | Latin letters where Arabic text was expected. Forced check only. | `as salam alaykum` |
| AR02 | warning | Arabic presentation form. Use the standard letter. | `ﷲ` |
| AR03 | warning | Tatweel at a word edge, or doubled. Suggestion removes it. | `سلامـ` |
| AR04 | error | Arabic vowel mark with no base letter. | A harakat mark at the start |
| AR05 | error | Bidi opening control never closed, or a closing control with no opening. | `سلام` then a left to right isolate with no close |
| AR06 | warning | Space before Arabic punctuation, or Latin punctuation inside Arabic text. Suggestion fixes it. | `كيف حالك?` |
| AR07 | warning | Digit systems mixed in one number. | `العدد ١2٣` |
| AR08 | error | Zero width joiner or non joiner not between Arabic letters. Suggestion removes it. | `سلام` then a non joiner at the end |
