//! T6 textcheck tests. Every code has a trigger test and a
//! clean test, fixtures drive the same codes, and property
//! tests feed random text with no panic allowed.

use likhon_core::textcheck::{
    base_direction, check_arabic, check_bangla, check_text, grapheme_count, line_grapheme_counts,
    Direction, TextIssue,
};
use proptest::prelude::*;

fn codes(issues: &[TextIssue]) -> Vec<&'static str> {
    issues.iter().map(|issue| issue.code).collect()
}

fn has(issues: &[TextIssue], code: &str) -> bool {
    issues.iter().any(|issue| issue.code == code)
}

#[test]
fn clean_bangla_sentence_has_zero_issues() {
    assert!(check_bangla("আমি বাংলায় কথা বলি।").is_empty());
    assert!(check_text("আমি বাংলায় কথা বলি।").is_empty());
}

#[test]
fn clean_arabic_sentence_has_zero_issues() {
    assert!(check_arabic("السلام عليكم؟").is_empty());
    assert!(check_text("السلام عليكم؟").is_empty());
}

#[test]
fn clean_english_has_zero_issues() {
    assert!(check_text("Hello world.").is_empty());
}

#[test]
fn tx01_replacement_character_triggers() {
    assert!(has(&check_text("ক\u{fffd}"), "TX01"));
}

#[test]
fn tx01_clean_text_has_no_replacement_issue() {
    assert!(!has(&check_text("ক"), "TX01"));
}

#[test]
fn tx02_control_character_triggers_and_suggestion_cleans() {
    let issues = check_text("ক\u{0007}খ");
    let issue = issues.iter().find(|i| i.code == "TX02").unwrap();
    let fixed = issue.suggestion.as_ref().unwrap();
    assert!(!has(&check_text(fixed), "TX02"));
}

#[test]
fn tx02_newline_and_tab_are_clean() {
    assert!(!has(&check_text("ক\nখ\tগ"), "TX02"));
}

#[test]
fn tx03_double_space_triggers() {
    assert!(has(&check_text("আমি  বলি"), "TX03"));
}

#[test]
fn tx03_single_space_is_clean() {
    assert!(!has(&check_text("আমি বলি"), "TX03"));
}

#[test]
fn tx04_long_line_triggers() {
    let line = "ক".repeat(43);
    assert!(has(&check_text(&line), "TX04"));
}

#[test]
fn tx04_line_at_limit_is_clean() {
    let line = "ক".repeat(42);
    assert!(!has(&check_text(&line), "TX04"));
}

#[test]
fn bn01_latin_transcript_triggers() {
    assert!(has(&check_bangla("ami banglay kotha boli"), "BN01"));
}

#[test]
fn bn01_bangla_script_is_clean() {
    assert!(!has(&check_bangla("আমি বাংলায়"), "BN01"));
}

#[test]
fn bn02_trailing_virama_triggers() {
    assert!(has(&check_bangla("ক্"), "BN02"));
}

#[test]
fn bn02_conjunct_is_clean() {
    assert!(!has(&check_bangla("ক্ষি"), "BN02"));
}

#[test]
fn bn03_joiner_at_edge_triggers() {
    assert!(has(&check_bangla("ক\u{200d}"), "BN03"));
}

#[test]
fn bn03_joiner_between_letters_is_clean() {
    assert!(!has(&check_bangla("ক্\u{200d}ষি"), "BN03"));
}

#[test]
fn bn04_vowel_sign_without_base_triggers() {
    assert!(has(&check_bangla("\u{09be}ক"), "BN04"));
}

#[test]
fn bn04_vowel_sign_with_base_is_clean() {
    assert!(!has(&check_bangla("কা"), "BN04"));
}

#[test]
fn bn05_decomposed_nukta_triggers_and_suggestion_cleans() {
    let issues = check_bangla("\u{09af}\u{09bc}");
    let issue = issues.iter().find(|i| i.code == "BN05").unwrap();
    let fixed = issue.suggestion.as_ref().unwrap();
    assert_eq!(fixed, "\u{09df}");
    assert!(!has(&check_bangla(fixed), "BN05"));
}

#[test]
fn bn05_precomposed_letter_is_clean() {
    assert!(!has(&check_bangla("\u{09df}"), "BN05"));
}

#[test]
fn bn06_space_before_danda_triggers_and_suggestion_cleans() {
    let issues = check_bangla("আমি বলি ।");
    let issue = issues.iter().find(|i| i.code == "BN06").unwrap();
    let fixed = issue.suggestion.as_ref().unwrap();
    assert!(!has(&check_bangla(fixed), "BN06"));
}

#[test]
fn bn06_danda_without_space_is_clean() {
    assert!(!has(&check_bangla("আমি বলি।"), "BN06"));
}

#[test]
fn bn07_mixed_digits_trigger() {
    assert!(has(&check_bangla("সাল ২০2৬"), "BN07"));
}

#[test]
fn bn07_one_digit_system_is_clean() {
    assert!(!has(&check_bangla("সাল ২০২৬"), "BN07"));
}

#[test]
fn bn08_double_vowel_sign_triggers() {
    assert!(has(&check_bangla("কাি"), "BN08"));
}

#[test]
fn bn08_single_vowel_sign_is_clean() {
    assert!(!has(&check_bangla("কি"), "BN08"));
}

#[test]
fn ar01_latin_transcript_triggers() {
    assert!(has(&check_arabic("as salam alaykum"), "AR01"));
}

#[test]
fn ar01_arabic_script_is_clean() {
    assert!(!has(&check_arabic("السلام"), "AR01"));
}

#[test]
fn ar02_presentation_form_triggers() {
    assert!(has(&check_arabic("\u{fdf2}"), "AR02"));
}

#[test]
fn ar02_standard_letters_are_clean() {
    assert!(!has(&check_arabic("الله"), "AR02"));
}

#[test]
fn ar03_tatweel_at_edge_triggers_and_suggestion_cleans() {
    let issues = check_arabic("سلام\u{0640}");
    let issue = issues.iter().find(|i| i.code == "AR03").unwrap();
    let fixed = issue.suggestion.as_ref().unwrap();
    assert!(!has(&check_arabic(fixed), "AR03"));
}

#[test]
fn ar03_tatweel_between_letters_is_clean() {
    assert!(!has(&check_arabic("س\u{0640}لام"), "AR03"));
}

#[test]
fn ar04_vowel_mark_without_base_triggers() {
    assert!(has(&check_arabic("\u{064e}سلام"), "AR04"));
}

#[test]
fn ar04_vowel_mark_with_base_is_clean() {
    assert!(!has(&check_arabic("بِسْمِ"), "AR04"));
}

#[test]
fn ar05_unclosed_isolate_triggers() {
    assert!(has(&check_arabic("سلام \u{2066}123"), "AR05"));
}

#[test]
fn ar05_closed_isolate_is_clean() {
    assert!(!has(&check_arabic("سلام \u{2066}123\u{2069}"), "AR05"));
}

#[test]
fn ar05_stray_closing_control_triggers() {
    assert!(has(&check_arabic("سلام\u{2069}"), "AR05"));
}

#[test]
fn ar06_latin_question_mark_triggers_and_suggestion_cleans() {
    let issues = check_arabic("كيف حالك?");
    let issue = issues.iter().find(|i| i.code == "AR06").unwrap();
    let fixed = issue.suggestion.as_ref().unwrap();
    assert!(!has(&check_arabic(fixed), "AR06"));
}

#[test]
fn ar06_arabic_question_mark_is_clean() {
    assert!(!has(&check_arabic("كيف حالك؟"), "AR06"));
}

#[test]
fn ar07_mixed_digits_trigger() {
    assert!(has(&check_arabic("العدد ١2٣"), "AR07"));
}

#[test]
fn ar07_one_digit_system_is_clean() {
    assert!(!has(&check_arabic("العدد ١٢٣"), "AR07"));
}

#[test]
fn ar08_joiner_at_edge_triggers() {
    assert!(has(&check_arabic("سلام\u{200c}"), "AR08"));
}

#[test]
fn ar08_joiner_between_letters_is_clean() {
    assert!(!has(&check_arabic("می\u{200c}خواهم"), "AR08"));
}

#[test]
fn grapheme_count_conjunct_is_one_cluster() {
    assert_eq!(grapheme_count("ক্ষি"), 1);
    assert_eq!(grapheme_count("ক্\u{200d}ষি"), 1);
    assert_eq!(grapheme_count("আমি"), 2);
}

#[test]
fn grapheme_count_arabic_marks_stay_with_letter() {
    assert_eq!(grapheme_count("بِ"), 1);
    assert_eq!(line_grapheme_counts("আমি\nবলি"), vec![2, 2]);
}

#[test]
fn base_direction_reads_bangla_arabic_and_digits() {
    assert_eq!(base_direction("আমি বলি"), Direction::Ltr);
    assert_eq!(base_direction("السلام عليكم"), Direction::Rtl);
    assert_eq!(base_direction("123"), Direction::Neutral);
}

#[test]
fn input_is_never_changed_by_checking() {
    let text = String::from("আমি বলি ।");
    let before = text.clone();
    let issues = check_bangla(&text);
    assert!(!issues.is_empty());
    assert_eq!(text, before);
}

#[test]
fn every_suggestion_rechecks_clean_for_its_code() {
    let samples = [
        check_text("ক\u{0007}খ"),
        check_bangla("\u{09af}\u{09bc}"),
        check_bangla("আমি বলি ।"),
        check_arabic("سلام\u{0640}"),
        check_arabic("كيف حالك?"),
        check_arabic("سلام \u{2069}"),
    ];
    for issues in samples {
        for issue in issues {
            if let Some(fixed) = &issue.suggestion {
                assert!(
                    !has(&check_text(fixed), issue.code)
                        && !has(&check_bangla(fixed), issue.code)
                        && !has(&check_arabic(fixed), issue.code),
                    "{} suggestion still triggers: {fixed:?}",
                    issue.code
                );
            }
        }
    }
}

fn run_fixture(json: &str, bangla: bool) {
    let cases: serde_json::Value = serde_json::from_str(json).unwrap();
    for case in cases.as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let text = case["text"].as_str().unwrap();
        let expect: Vec<&str> = case["expect"]
            .as_array()
            .unwrap()
            .iter()
            .map(|code| code.as_str().unwrap())
            .collect();
        let issues = if bangla {
            check_bangla(text)
        } else {
            check_arabic(text)
        };
        let found = codes(&issues);
        for code in &expect {
            assert!(found.contains(code), "{name}: wanted {code}, got {found:?}");
        }
        if expect.is_empty() {
            assert!(issues.is_empty(), "{name}: wanted clean, got {issues:?}");
        }
    }
}

#[test]
fn bn_fixture_cases_match() {
    run_fixture(include_str!("fixtures/bn_cases.json"), true);
}

#[test]
fn ar_fixture_cases_match() {
    run_fixture(include_str!("fixtures/ar_cases.json"), false);
}

#[test]
fn t4_bangla_words_are_clean_and_latin_form_is_flagged() {
    // The T4 clip words, বাজে আসা অংশ বসা. The tiny model
    // wrote Bangla speech in Latin letters, baji, asha,
    // angshu, bossa, so the forced
    // Bangla check on a Latin form must flag BN01 while the
    // Bangla script form stays clean.
    assert!(check_bangla("বাজে আসা অংশ বসা").is_empty());
    let latin = check_bangla("baji, asha, angshu, bossa");
    assert!(has(&latin, "BN01"), "got {latin:?}");
}

proptest! {
    #[test]
    fn random_text_never_panics(text in ".{0,200}") {
        let _ = check_text(&text);
        let _ = check_bangla(&text);
        let _ = check_arabic(&text);
        let _ = grapheme_count(&text);
        let _ = base_direction(&text);
    }

    #[test]
    fn random_script_mix_never_panics(
        text in "[কখগািীুূৃেৈোৌ্ংঃঁয়ড়ঢ়০১২৩৪৫৬৭৮৯। ابتثجحخدذرزسشصضطظعغفقكلمنهوي٠١٢٣٤٥٦٧٨٩،؛؟ـًٌٍَُِّْٰ‌‍\u{2066}\u{2069}\u{202a}\u{202d}\u{202c}a-zA-Z0-9 .,?!]{0,120}"
    ) {
        for issue in check_text(&text) {
            prop_assert!(issue.start <= issue.end);
            prop_assert!(issue.end <= text.len());
            prop_assert!(text.is_char_boundary(issue.start));
            prop_assert!(text.is_char_boundary(issue.end));
        }
    }
}

#[test]
fn tx05_three_lines_trigger_and_two_lines_clean() {
    use likhon_core::textcheck::{check_cue, CheckOptions};
    let options = CheckOptions::default();
    assert!(has(
        &check_cue("one\ntwo\nthree", 0, 3000, &options),
        "TX05"
    ));
    assert!(!has(&check_cue("one\ntwo", 0, 3000, &options), "TX05"));
}

#[test]
fn tx06_fast_cue_triggers_and_slow_cue_clean() {
    use likhon_core::textcheck::{check_cue, CheckOptions};
    let options = CheckOptions::default();
    assert!(has(
        &check_cue("this cue is far too fast to read", 0, 500, &options),
        "TX06"
    ));
    assert!(!has(&check_cue("slow enough", 0, 2000, &options), "TX06"));
}

#[test]
fn layout_options_change_the_limits() {
    use likhon_core::textcheck::{check_cue, CheckOptions};
    let strict = CheckOptions {
        max_chars_per_line: 5,
        max_lines_per_cue: 1,
        max_chars_per_second: 5,
    };
    let issues = check_cue("longer line\nsecond", 0, 1000, &strict);
    assert!(has(&issues, "TX04"));
    assert!(has(&issues, "TX05"));
    assert!(has(&issues, "TX06"));
    let relaxed = CheckOptions {
        max_chars_per_line: 80,
        max_lines_per_cue: 4,
        max_chars_per_second: 60,
    };
    let issues = check_cue("longer line\nsecond", 0, 1000, &relaxed);
    assert!(!has(&issues, "TX04"));
    assert!(!has(&issues, "TX05"));
    assert!(!has(&issues, "TX06"));
}
