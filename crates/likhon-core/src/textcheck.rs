//! Bangla and Arabic text checks for subtitle cues. T6.
//!
//! The checker only reports. It never changes the input text.
//! Where a safe fix is known, the issue carries a suggestion
//! holding the full corrected text, so a caller can show it,
//! apply it by choice, and check the suggestion again.
//!
//! [`check_text`] runs the general checks plus the Bangla
//! checks when Bangla letters are present and the Arabic
//! checks when Arabic letters are present. [`check_bangla`]
//! and [`check_arabic`] force one language, which is how a
//! Bangla transcript written in Latin letters gets flagged:
//! the caller knows the expected language, the text alone
//! does not say so.
//!
//! Issue codes are stable strings. TX codes are general,
//! BN codes are Bangla and AR codes are Arabic. Every code
//! has a trigger test and a clean test in `tests/textcheck.rs`
//! and cases in the `bn_cases.json` and `ar_cases.json`
//! fixtures.

use unicode_bidi::{BidiInfo, Level};
use unicode_segmentation::UnicodeSegmentation;

/// How serious one issue is. Errors break rendering or
/// reading. Warnings are worth a look before export.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    /// Worth a look. The text still renders.
    Warning,
    /// Broken text. Rendering or reading suffers.
    Error,
}

/// One reported problem. `start` and `end` are byte offsets
/// into the checked text. `suggestion`, when present, is the
/// full corrected text, never a silent edit of the input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextIssue {
    /// Stable code, for example `BN02`.
    pub code: &'static str,
    /// Warning or error.
    pub severity: Severity,
    /// Byte offset where the problem starts.
    pub start: usize,
    /// Byte offset where the problem ends.
    pub end: usize,
    /// Plain words naming the problem.
    pub message: String,
    /// Full corrected text when a safe fix is known.
    pub suggestion: Option<String>,
}

/// Base direction of a line, from the Unicode bidi rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// Left to right.
    Ltr,
    /// Right to left.
    Rtl,
    /// No strong direction character found.
    Neutral,
}

/// Longest subtitle line the checker allows, in grapheme
/// clusters. Longer lines get TX04.
pub const MAX_LINE_GRAPHEMES: usize = 42;

/// Layout limits for one cue. The defaults are the subtitle
/// norms Likhon ships with, 42 characters per line, 2 lines
/// per cue and 20 characters per second. A caller may pass
/// other limits, for a phone screen or a broadcast spec.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CheckOptions {
    /// Longest line allowed, in grapheme clusters. TX04.
    pub max_chars_per_line: usize,
    /// Most lines allowed in one cue. TX05.
    pub max_lines_per_cue: usize,
    /// Fastest reading speed allowed, grapheme clusters per
    /// second of cue time. TX06.
    pub max_chars_per_second: usize,
}

impl Default for CheckOptions {
    fn default() -> Self {
        Self {
            max_chars_per_line: MAX_LINE_GRAPHEMES,
            max_lines_per_cue: 2,
            max_chars_per_second: 20,
        }
    }
}

/// Count grapheme clusters, the units a reader sees. A
/// Bangla conjunct joined with a virama counts as one.
pub fn grapheme_count(text: &str) -> usize {
    text.graphemes(true).count()
}

/// Grapheme cluster count for each line of the text.
pub fn line_grapheme_counts(text: &str) -> Vec<usize> {
    text.lines().map(grapheme_count).collect()
}

/// Base direction of the first paragraph, using the
/// unicode-bidi implementation of the Unicode bidi rules.
pub fn base_direction(text: &str) -> Direction {
    let info = BidiInfo::new(text, None);
    match info.paragraphs.first() {
        Some(paragraph) if paragraph.level == Level::rtl() => Direction::Rtl,
        Some(_) if text.chars().any(|c| c.is_alphabetic()) => Direction::Ltr,
        _ => Direction::Neutral,
    }
}

fn issue(
    code: &'static str,
    severity: Severity,
    start: usize,
    end: usize,
    message: &str,
    suggestion: Option<String>,
) -> TextIssue {
    TextIssue {
        code,
        severity,
        start,
        end,
        message: message.to_string(),
        suggestion,
    }
}

fn replaced(text: &str, start: usize, end: usize, with: &str) -> String {
    let mut out = String::with_capacity(text.len());
    out.push_str(&text[..start]);
    out.push_str(with);
    out.push_str(&text[end..]);
    out
}

fn is_bangla(c: char) -> bool {
    ('\u{0980}'..='\u{09ff}').contains(&c)
}

fn is_arabic(c: char) -> bool {
    ('\u{0600}'..='\u{06ff}').contains(&c)
        || ('\u{0750}'..='\u{077f}').contains(&c)
        || ('\u{08a0}'..='\u{08ff}').contains(&c)
}

fn is_latin(c: char) -> bool {
    c.is_ascii_alphabetic()
}

/// General checks plus the script checks the text calls for,
/// with the default layout limits.
pub fn check_text(text: &str) -> Vec<TextIssue> {
    check_text_with_options(text, &CheckOptions::default())
}

/// General checks plus the script checks the text calls for,
/// with caller layout limits for the line length check.
pub fn check_text_with_options(text: &str, options: &CheckOptions) -> Vec<TextIssue> {
    let mut out = check_general(text, options);
    if text.chars().any(is_bangla) {
        out.extend(check_bangla_inner(text, false));
    }
    if text.chars().any(is_arabic) {
        out.extend(check_arabic_inner(text, false));
    }
    sort_issues(&mut out);
    out
}

/// Bangla checks, forced. Latin letters are flagged even
/// when no Bangla letter is present, so a Bangla transcript
/// in Latin letters does not pass as clean.
pub fn check_bangla(text: &str) -> Vec<TextIssue> {
    let mut out = check_general(text, &CheckOptions::default());
    out.extend(check_bangla_inner(text, true));
    sort_issues(&mut out);
    out
}

/// Arabic checks, forced. Latin letters are flagged even
/// when no Arabic letter is present.
pub fn check_arabic(text: &str) -> Vec<TextIssue> {
    let mut out = check_general(text, &CheckOptions::default());
    out.extend(check_arabic_inner(text, true));
    sort_issues(&mut out);
    out
}

/// Every check for one timed cue. Text checks plus the
/// layout checks that need the cue times, lines per cue
/// TX05 and characters per second TX06. This is the one
/// entry point the document issues method calls per cue, so
/// checking a cue list is checking each cue with this.
pub fn check_cue(text: &str, start_ms: u64, end_ms: u64, options: &CheckOptions) -> Vec<TextIssue> {
    let mut out = check_text_with_options(text, options);
    let lines = if text.is_empty() {
        0
    } else {
        text.split('\n').count()
    };
    if lines > options.max_lines_per_cue {
        out.push(issue(
            "TX05",
            Severity::Warning,
            0,
            text.len(),
            &format!("cue has more than {} lines", options.max_lines_per_cue),
            None,
        ));
    }
    let duration_ms = end_ms.saturating_sub(start_ms);
    let graphemes = grapheme_count(text);
    if duration_ms > 0
        && graphemes.saturating_mul(1000)
            > options
                .max_chars_per_second
                .saturating_mul(duration_ms as usize)
    {
        out.push(issue(
            "TX06",
            Severity::Warning,
            0,
            text.len(),
            &format!(
                "cue reads faster than {} characters per second",
                options.max_chars_per_second
            ),
            None,
        ));
    }
    sort_issues(&mut out);
    out
}

fn sort_issues(out: &mut [TextIssue]) {
    out.sort_by_key(|i| (i.start, i.code));
}

fn check_general(text: &str, options: &CheckOptions) -> Vec<TextIssue> {
    let mut out = Vec::new();
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    for (index, &(at, c)) in chars.iter().enumerate() {
        let end = at + c.len_utf8();
        if c == '\u{fffd}' {
            out.push(issue(
                "TX01",
                Severity::Error,
                at,
                end,
                "replacement character, some text was lost on decode",
                None,
            ));
        }
        if c.is_control() && c != '\n' && c != '\t' {
            out.push(issue(
                "TX02",
                Severity::Error,
                at,
                end,
                "control character inside subtitle text",
                Some(replaced(text, at, end, "")),
            ));
        }
        if c == ' ' {
            let next_is_space = chars.get(index + 1).is_some_and(|&(_, n)| n == ' ');
            let at_line_edge = index == 0
                || chars[index - 1].1 == '\n'
                || chars.get(index + 1).is_none_or(|&(_, n)| n == '\n');
            if next_is_space || at_line_edge {
                out.push(issue(
                    "TX03",
                    Severity::Warning,
                    at,
                    end,
                    "extra space at a line edge or doubled space",
                    Some(replaced(text, at, end, "")),
                ));
            }
        }
    }
    let mut offset = 0usize;
    for line in text.split('\n') {
        if grapheme_count(line) > options.max_chars_per_line {
            out.push(issue(
                "TX04",
                Severity::Warning,
                offset,
                offset + line.len(),
                &format!(
                    "subtitle line longer than {} grapheme clusters",
                    options.max_chars_per_line
                ),
                None,
            ));
        }
        offset += line.len() + 1;
    }
    out
}

fn latin_runs(text: &str) -> Vec<(usize, usize)> {
    let mut runs = Vec::new();
    let mut start: Option<usize> = None;
    for (at, c) in text.char_indices() {
        if is_latin(c) {
            start.get_or_insert(at);
        } else if let Some(begin) = start.take() {
            runs.push((begin, at));
        }
    }
    if let Some(begin) = start {
        runs.push((begin, text.len()));
    }
    runs
}

fn joiner_issues(
    text: &str,
    code: &'static str,
    script: fn(char) -> bool,
    name: &str,
) -> Vec<TextIssue> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut out = Vec::new();
    for (index, &(at, c)) in chars.iter().enumerate() {
        if c != '\u{200d}' && c != '\u{200c}' {
            continue;
        }
        let before_ok = index > 0 && script(chars[index - 1].1);
        let after_ok = chars.get(index + 1).is_some_and(|&(_, next)| script(next));
        if !before_ok || !after_ok {
            out.push(issue(
                code,
                Severity::Error,
                at,
                at + c.len_utf8(),
                &format!("joiner not between {name} letters"),
                Some(replaced(text, at, at + c.len_utf8(), "")),
            ));
        }
    }
    out
}

fn mixed_digit_issues(
    text: &str,
    code: &'static str,
    systems: &[fn(char) -> bool],
    message: &str,
) -> Vec<TextIssue> {
    let mut out = Vec::new();
    let mut token_start: Option<usize> = None;
    let mut seen: Vec<bool> = vec![false; systems.len()];
    let flush = |out: &mut Vec<TextIssue>, start: Option<usize>, end: usize, seen: &[bool]| {
        if let Some(begin) = start {
            if seen.iter().filter(|&&s| s).count() > 1 {
                out.push(issue(code, Severity::Warning, begin, end, message, None));
            }
        }
    };
    for (at, c) in text.char_indices() {
        let system = systems.iter().position(|check| check(c));
        match system {
            Some(which) => {
                token_start.get_or_insert(at);
                seen[which] = true;
            }
            None => {
                flush(&mut out, token_start.take(), at, &seen);
                seen = vec![false; systems.len()];
            }
        }
    }
    flush(&mut out, token_start.take(), text.len(), &seen);
    out
}

fn space_before_punct_issues(
    text: &str,
    code: &'static str,
    punct: &[char],
    message: &str,
) -> Vec<TextIssue> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut out = Vec::new();
    for (index, &(at, c)) in chars.iter().enumerate() {
        if punct.contains(&c) && index > 0 && chars[index - 1].1 == ' ' {
            let space_at = chars[index - 1].0;
            out.push(issue(
                code,
                Severity::Warning,
                space_at,
                at + c.len_utf8(),
                message,
                Some(replaced(text, space_at, space_at + 1, "")),
            ));
        }
    }
    out
}

fn check_bangla_inner(text: &str, forced: bool) -> Vec<TextIssue> {
    let mut out = Vec::new();
    let chars: Vec<(usize, char)> = text.char_indices().collect();

    if forced {
        for (begin, end) in latin_runs(text) {
            out.push(issue(
                "BN01",
                Severity::Warning,
                begin,
                end,
                "Latin letters where Bangla text was expected",
                None,
            ));
        }
    }

    // BN02 trailing virama, BN04 dependent sign with no base,
    // BN08 two dependent vowel signs in a row.
    let dependent = |c: char| {
        matches!(
            c,
            '\u{0981}'..='\u{0983}'
                | '\u{09bc}'
                | '\u{09be}'..='\u{09c4}'
                | '\u{09c7}'..='\u{09c8}'
                | '\u{09cb}'..='\u{09cd}'
                | '\u{09d7}'
                | '\u{09e2}'..='\u{09e3}'
                | '\u{09fe}'
        )
    };
    let vowel_sign = |c: char| {
        matches!(
            c,
            '\u{09be}'..='\u{09c4}' | '\u{09c7}'..='\u{09c8}' | '\u{09cb}'..='\u{09cc}'
        )
    };
    for (index, &(at, c)) in chars.iter().enumerate() {
        let end = at + c.len_utf8();
        if c == '\u{09cd}' {
            let next = chars.get(index + 1).map(|&(_, n)| n);
            let joins = next.is_some_and(|n| is_bangla(n) || n == '\u{200d}');
            if !joins {
                out.push(issue(
                    "BN02",
                    Severity::Error,
                    at,
                    end,
                    "virama at a word edge, the conjunct is broken",
                    None,
                ));
            }
        }
        if dependent(c) {
            let before_ok = index > 0 && is_bangla(chars[index - 1].1);
            if !before_ok {
                out.push(issue(
                    "BN04",
                    Severity::Error,
                    at,
                    end,
                    "dependent Bangla sign with no base letter",
                    None,
                ));
            }
        }
        if vowel_sign(c) && index > 0 && vowel_sign(chars[index - 1].1) {
            out.push(issue(
                "BN08",
                Severity::Error,
                at,
                end,
                "two Bangla vowel signs in a row",
                None,
            ));
        }
    }

    out.extend(joiner_issues(text, "BN03", is_bangla, "Bangla"));

    // BN05 decomposed nukta forms with a precomposed letter.
    for (pair, single) in [
        ("\u{09af}\u{09bc}", "\u{09df}"),
        ("\u{09a1}\u{09bc}", "\u{09dc}"),
        ("\u{09a2}\u{09bc}", "\u{09dd}"),
    ] {
        let mut from = 0usize;
        while let Some(found) = text[from..].find(pair) {
            let at = from + found;
            out.push(issue(
                "BN05",
                Severity::Warning,
                at,
                at + pair.len(),
                "decomposed nukta form, precomposed letter exists",
                Some(replaced(text, at, at + pair.len(), single)),
            ));
            from = at + pair.len();
        }
    }

    out.extend(space_before_punct_issues(
        text,
        "BN06",
        &['\u{0964}', ',', '?', '!'],
        "space before punctuation in Bangla text",
    ));

    out.extend(mixed_digit_issues(
        text,
        "BN07",
        &[
            (|c: char| ('\u{09e6}'..='\u{09ef}').contains(&c)) as fn(char) -> bool,
            (|c: char| c.is_ascii_digit()) as fn(char) -> bool,
        ],
        "Bangla and Latin digits mixed in one number",
    ));
    out
}

fn check_arabic_inner(text: &str, forced: bool) -> Vec<TextIssue> {
    let mut out = Vec::new();
    let chars: Vec<(usize, char)> = text.char_indices().collect();

    if forced {
        for (begin, end) in latin_runs(text) {
            out.push(issue(
                "AR01",
                Severity::Warning,
                begin,
                end,
                "Latin letters where Arabic text was expected",
                None,
            ));
        }
    }

    let harakat = |c: char| {
        matches!(
            c,
            '\u{064b}'..='\u{065f}' | '\u{0670}' | '\u{06d6}'..='\u{06dc}'
        )
    };
    for (index, &(at, c)) in chars.iter().enumerate() {
        let end = at + c.len_utf8();
        if ('\u{fb50}'..='\u{fdff}').contains(&c) || ('\u{fe70}'..='\u{feff}').contains(&c) {
            out.push(issue(
                "AR02",
                Severity::Warning,
                at,
                end,
                "Arabic presentation form, use the standard letter",
                None,
            ));
        }
        if c == '\u{0640}' {
            let before_ok = index > 0 && is_arabic(chars[index - 1].1) && chars[index - 1].1 != c;
            let after_ok = chars
                .get(index + 1)
                .is_some_and(|&(_, n)| is_arabic(n) && n != c);
            if !before_ok || !after_ok {
                out.push(issue(
                    "AR03",
                    Severity::Warning,
                    at,
                    end,
                    "tatweel at a word edge or doubled",
                    Some(replaced(text, at, end, "")),
                ));
            }
        }
        if harakat(c) {
            let before_ok = index > 0
                && (is_arabic(chars[index - 1].1) && !harakat(chars[index - 1].1)
                    || harakat(chars[index - 1].1));
            if !before_ok {
                out.push(issue(
                    "AR04",
                    Severity::Error,
                    at,
                    end,
                    "Arabic vowel mark with no base letter",
                    None,
                ));
            }
        }
    }

    // AR05 unbalanced bidi embedding and isolate controls.
    let mut stack: Vec<(usize, char)> = Vec::new();
    for &(at, c) in &chars {
        match c {
            '\u{202a}' | '\u{202b}' | '\u{202d}' | '\u{202e}' | '\u{2066}'..='\u{2068}' => {
                stack.push((at, c))
            }
            '\u{202c}' | '\u{2069}' if stack.pop().is_none() => {
                out.push(issue(
                    "AR05",
                    Severity::Error,
                    at,
                    at + c.len_utf8(),
                    "bidi closing control with no opening control",
                    Some(replaced(text, at, at + c.len_utf8(), "")),
                ));
            }
            _ => {}
        }
    }
    for (at, c) in stack {
        out.push(issue(
            "AR05",
            Severity::Error,
            at,
            at + c.len_utf8(),
            "bidi opening control never closed",
            None,
        ));
    }

    // AR06 space before Arabic punctuation, and Latin
    // punctuation inside Arabic text with an Arabic fix.
    out.extend(space_before_punct_issues(
        text,
        "AR06",
        &['\u{060c}', '\u{061b}', '\u{061f}'],
        "space before Arabic punctuation",
    ));
    if text.chars().any(is_arabic) {
        for &(at, c) in &chars {
            let fix = match c {
                ',' => Some("\u{060c}"),
                ';' => Some("\u{061b}"),
                '?' => Some("\u{061f}"),
                _ => None,
            };
            if let Some(fix) = fix {
                out.push(issue(
                    "AR06",
                    Severity::Warning,
                    at,
                    at + c.len_utf8(),
                    "Latin punctuation inside Arabic text",
                    Some(replaced(text, at, at + c.len_utf8(), fix)),
                ));
            }
        }
    }

    out.extend(mixed_digit_issues(
        text,
        "AR07",
        &[
            (|c: char| ('\u{0660}'..='\u{0669}').contains(&c)) as fn(char) -> bool,
            (|c: char| ('\u{06f0}'..='\u{06f9}').contains(&c)) as fn(char) -> bool,
            (|c: char| c.is_ascii_digit()) as fn(char) -> bool,
        ],
        "digit systems mixed in one number",
    ));

    out.extend(joiner_issues(text, "AR08", is_arabic, "Arabic"));
    out
}
