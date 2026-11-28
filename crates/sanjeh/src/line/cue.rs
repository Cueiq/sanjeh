#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedCue {
    pub text: String,
    pub voices: u8,
}

/// Converts a raw subtitle cue into the text that should be measured.
pub fn prepare_cue(text: &str) -> PreparedCue {
    let text = strip_markup(text);
    let text = strip_ass_override_tags(&text);
    let text = strip_sound_annotations(&text);

    let (text, named_voices) = strip_speaker_labels(&text);
    let (text, dialogue_markers) = strip_dialogue_dashes(&text);

    let text = normalize_whitespace(&text);

    PreparedCue {
        text,
        voices: if named_voices >= 2 || dialogue_markers >= 2 {
            2
        } else {
            1
        },
    }
}

fn strip_markup(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut i = 0;

    while i < text.len() {
        let ch = text[i..].chars().next().expect("valid character boundary");

        if ch == '<' {
            if let Some(end) = text[i + 1..].find('>') {
                let tag = &text[i + 1..i + 1 + end];

                if is_html_tag(tag) {
                    i += end + 2;
                    continue;
                }
            }
        }

        result.push(ch);
        i += ch.len_utf8();
    }

    result
}

fn is_html_tag(tag: &str) -> bool {
    let tag = tag.strip_prefix('/').unwrap_or(tag);

    let name = tag
        .split(|ch: char| ch.is_ascii_whitespace() || ch == '/')
        .next()
        .unwrap_or("");

    name.chars().next().is_some_and(|ch| ch.is_ascii_alphabetic())
        && name.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-')
}

fn strip_ass_override_tags(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut i = 0;

    while i < text.len() {
        let ch = text[i..].chars().next().expect("valid character boundary");

        if ch == '{' {
            if let Some(end) = text[i + 1..].find('}') {
                let tag = &text[i + 1..i + 1 + end];

                if is_ass_override_tag(tag) {
                    i += end + 2;
                    continue;
                }
            }
        }

        result.push(ch);
        i += ch.len_utf8();
    }

    result
}

fn is_ass_override_tag(tag: &str) -> bool {
    tag.trim()
        .strip_prefix('\\')
        .and_then(|tag| tag.chars().next())
        .is_some_and(|ch| ch.is_ascii_alphabetic())
}

fn strip_sound_annotations(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut i = 0;

    while i < text.len() {
        let ch = text[i..].chars().next().expect("valid character boundary");

        let closing = match ch {
            '[' => Some(']'),
            '(' => Some(')'),
            _ => None,
        };

        if let Some(closing) = closing {
            if let Some(end) = text[i + ch.len_utf8()..].find(closing) {
                let content_start = i + ch.len_utf8();
                let content_end = content_start + end;
                let annotation = &text[content_start..content_end];

                if ch == '[' || is_sound_annotation(annotation) {
                    i = content_end + closing.len_utf8();
                    continue;
                }
            }
        }

        if ch != '♪' {
            result.push(ch);
        }

        i += ch.len_utf8();
    }

    result
}

fn is_sound_annotation(annotation: &str) -> bool {
    let annotation = annotation
        .trim()
        .trim_matches(|ch: char| ch == '.' || ch == '!' || ch == '?');

    let has_letters = annotation.chars().any(|ch| ch.is_alphabetic());

    let all_letters_are_uppercase = annotation
        .chars()
        .filter(|ch| ch.is_alphabetic())
        .all(|ch| ch.is_uppercase());

    if has_letters && all_letters_are_uppercase {
        return true;
    }

    let normalized = annotation.to_ascii_lowercase();

    matches!(
        normalized.as_str(),
        "♪" | "music"
            | "music playing"
            | "laugh"
            | "laughs"
            | "laughing"
            | "laughter"
            | "chuckle"
            | "chuckles"
            | "chuckles softly"
            | "chuckling"
            | "sigh"
            | "sighs"
            | "gasp"
            | "gasps"
            | "gasping"
            | "cry"
            | "cries"
            | "crying"
            | "sob"
            | "sobs"
            | "sobbing"
            | "applause"
            | "silence"
            | "inaudible"
            | "indistinct"
            | "cough"
            | "coughs"
            | "coughing"
            | "groan"
            | "groans"
            | "scream"
            | "screams"
            | "screaming"
            | "door slams"
            | "phone ringing"
    )
}

fn strip_speaker_labels(text: &str) -> (String, usize) {
    let mut ranges = Vec::new();
    let mut segment_start = 0;
    let mut voices = std::collections::HashSet::new();

    for (index, ch) in text.char_indices() {
        if ch == ':' {
            let segment = &text[segment_start..index];

            if is_speaker_label(segment) {
                let leading_whitespace = segment.len() - segment.trim_start().len();
                ranges.push((segment_start + leading_whitespace, index + 1));
                voices.insert(segment.trim().to_ascii_lowercase());
            }

            segment_start = index + ch.len_utf8();
        } else if matches!(ch, '.' | '?' | '!' | '\n' | '\r' | '—' | '–') {
            segment_start = index + ch.len_utf8();
        }
    }

    let mut result = text.to_owned();

    for (start, end) in ranges.into_iter().rev() {
        result.replace_range(start..end, "");
    }

    (result, voices.len())
}

fn is_speaker_label(label: &str) -> bool {
    let label = label.trim();

    !label.is_empty()
        && label.chars().any(|ch| ch.is_ascii_alphabetic())
        && label.chars().all(|ch| {
            ch.is_ascii_uppercase() || ch.is_ascii_digit() || ch.is_ascii_whitespace() || ch == '\'' || ch == '-'
        })
}

fn strip_dialogue_dashes(text: &str) -> (String, usize) {
    let mut ranges = Vec::new();
    let mut markers = 0;
    let mut segment_start = 0;
    let mut line_start = 0;

    let cue_starts_with_dash = text
        .trim_start()
        .chars()
        .next()
        .is_some_and(|ch| matches!(ch, '-' | '–' | '—'));

    for (index, ch) in text.char_indices() {
        if matches!(ch, '\n' | '\r') {
            segment_start = index + ch.len_utf8();
            line_start = segment_start;
            continue;
        }

        if matches!(ch, '.' | '?' | '!') {
            segment_start = index + ch.len_utf8();
            continue;
        }

        if !matches!(ch, '-' | '–' | '—') {
            continue;
        }

        let line_prefix = &text[line_start..index];
        let sentence_prefix = &text[segment_start..index];

        if line_prefix.trim().is_empty() || (cue_starts_with_dash && sentence_prefix.trim().is_empty()) {
            ranges.push((index, index + ch.len_utf8()));
            markers += 1;
        }
    }

    let mut result = text.to_owned();

    for (start, end) in ranges.into_iter().rev() {
        result.replace_range(start..end, "");
    }

    (result, markers)
}

fn normalize_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::{prepare_cue, strip_sound_annotations};

    #[test]
    fn strips_markup_and_sound_annotations() {
        let cue = "<i>Hello there.</i> [music] (laughs) ♪";

        let prepared = prepare_cue(cue);

        assert_eq!(prepared.text, "Hello there.");
        assert_eq!(prepared.voices, 1);
    }

    #[test]
    fn repeated_speaker_label_does_not_mean_two_voices() {
        let prepared = prepare_cue("STUART: Hello. STUART: What now?");

        assert_eq!(prepared.text, "Hello. What now?");
        assert_eq!(prepared.voices, 1);
    }

    #[test]
    fn preserves_words_inside_ordinary_parentheses() {
        let prepared = prepare_cue("I (really) mean it.");

        assert_eq!(prepared.text, "I (really) mean it.");
    }

    #[test]
    fn strips_named_speakers_and_counts_voices() {
        let prepared = prepare_cue("STUART: Hello. CHUCK: Hey.");

        assert_eq!(prepared.text, "Hello. Hey.");
        assert_eq!(prepared.voices, 2);
    }

    #[test]
    fn counts_dialogue_dashes() {
        let prepared = prepare_cue("- What are you doing?\n- What?");

        assert_eq!(prepared.text, "What are you doing? What?");
        assert_eq!(prepared.voices, 2);
    }

    #[test]
    fn leaves_single_speaker_at_one_voice() {
        let prepared = prepare_cue("STUART: Hello there.");

        assert_eq!(prepared.text, "Hello there.");
        assert_eq!(prepared.voices, 1);
    }

    #[test]
    fn preserves_non_annotation_parentheses() {
        let text = strip_sound_annotations("I (really) mean it.");

        assert_eq!(text, "I (really) mean it.");
    }

    #[test]
    fn one_dialogue_dash_does_not_mean_two_voices() {
        let prepared = prepare_cue("- What?");

        assert_eq!(prepared.text, "What?");
        assert_eq!(prepared.voices, 1);
    }

    #[test]
    fn strips_any_square_bracket_annotation() {
        let prepared = prepare_cue("[MUSIC PLAYING] Hello there.");

        assert_eq!(prepared.text, "Hello there.");
        assert_eq!(prepared.voices, 1);
    }

    #[test]
    fn dashes_inside_a_sentence_do_not_count_as_dialogue_markers() {
        let prepared = prepare_cue("I was - you know - tired.");

        assert_eq!(prepared.text, "I was - you know - tired.");
        assert_eq!(prepared.voices, 1);
    }

    #[test]
    fn counts_dialogue_dashes_on_the_same_line() {
        let prepared = prepare_cue("- What? - Nothing.");

        assert_eq!(prepared.text, "What? Nothing.");
        assert_eq!(prepared.voices, 2);
    }

    #[test]
    fn counts_dialogue_dashes_without_spaces() {
        let prepared = prepare_cue("-What?\n-Nothing.");

        assert_eq!(prepared.text, "What? Nothing.");
        assert_eq!(prepared.voices, 2);
    }

    #[test]
    fn counts_dialogue_dashes_after_sentence_end_without_spaces() {
        let prepared = prepare_cue("-Run! -Wait!");

        assert_eq!(prepared.text, "Run! Wait!");
        assert_eq!(prepared.voices, 2);
    }

    #[test]
    fn strips_common_parenthesized_sound_annotations() {
        let prepared = prepare_cue("(MUSIC PLAYING) (chuckles softly) Hi.");

        assert_eq!(prepared.text, "Hi.");
        assert_eq!(prepared.voices, 1);
    }

    #[test]
    fn preserves_ordinary_parentheses_starting_with_door_or_phone() {
        let prepared = prepare_cue("(phone number) and (door number).");

        assert_eq!(prepared.text, "(phone number) and (door number).");
    }

    #[test]
    fn strips_parenthesized_music_symbol() {
        let prepared = prepare_cue("(♪) Hello.");

        assert_eq!(prepared.text, "Hello.");
    }

    #[test]
    fn preserves_sentence_dash_in_non_dialogue_cue() {
        let prepared = prepare_cue("Hello. - I forgot something.");

        assert_eq!(prepared.text, "Hello. - I forgot something.");
        assert_eq!(prepared.voices, 1);
    }

    #[test]
    fn preserves_ordinary_music_parentheses() {
        let prepared = prepare_cue("(music theory) is interesting.");

        assert_eq!(prepared.text, "(music theory) is interesting.");
    }

    #[test]
    fn preserves_less_than_text_that_is_not_markup() {
        let prepared = prepare_cue("I <3 you so much…");

        assert_eq!(prepared.text, "I <3 you so much…");
        assert_eq!(prepared.voices, 1);
    }

    #[test]
    fn strips_ass_override_tags() {
        let prepared = prepare_cue(r"{\an8}Hello{\i1} there{\i0}.");

        assert_eq!(prepared.text, "Hello there.");
        assert_eq!(prepared.voices, 1);
    }

    #[test]
    fn strips_all_caps_parenthesized_annotations() {
        let prepared = prepare_cue("(SOME BACKGROUND NOISE) Hi.");

        assert_eq!(prepared.text, "Hi.");
        assert_eq!(prepared.voices, 1);
    }

    #[test]
    fn preserves_angle_bracket_text_that_is_not_markup() {
        let prepared = prepare_cue("Compare x < y > z.");

        assert_eq!(prepared.text, "Compare x < y > z.");

        let prepared = prepare_cue("Visit <https://example.com> now.");

        assert_eq!(prepared.text, "Visit <https://example.com> now.");
    }
}
