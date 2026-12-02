//! Whether English has a word, from a dictionary list bundled with Sanjeh:
//! one lowercase word a line, 370,105 of them (dwyl's english-words, the
//! Unlicense; the notice is in `data/words/NOTICE.md`). The placement's
//! made-up word generator (`placement::made_up`) must refuse anything real,
//! and the pronouncing table alone misses many real words — *weald*,
//! *lascar*, *subtractive*, *colorist* — for it holds what words sound
//! like, not every word English has. The list is cast wide on purpose:
//! refusing a made-up word no dictionary has costs one candidate, while
//! letting a real word through costs a test item.

use std::io::Read;
use std::sync::LazyLock;

use flate2::read::GzDecoder;

const LIST: &[u8] = include_bytes!("../../../data/words/english-words.txt.gz");

/// The list as it is bundled — one lowercase word a line, sorted by the
/// word's bytes — and where each line starts. A word is found by halving
/// the lines, never copied out one by one: the pronouncing table's 126,000
/// words as a map took tens of megabytes (review, 2026-10-06), and this
/// list has nearly three times as many.
struct List {
    text: String,
    lines: Vec<u32>,
}

impl List {
    fn has(&self, word: &str) -> bool {
        self.lines
            .binary_search_by(|start| {
                let rest = &self.text[*start as usize..];
                rest[..rest.find('\n').unwrap_or(rest.len())].cmp(word)
            })
            .is_ok()
    }
}

static WORDS: LazyLock<List> = LazyLock::new(|| {
    let mut text = String::new();
    GzDecoder::new(LIST)
        .read_to_string(&mut text)
        .expect("the words list is a gzip of UTF-8");
    let lines = std::iter::once(0)
        .chain(text.match_indices('\n').map(|(at, _)| at + 1))
        .filter(|start| *start < text.len())
        .map(|start| u32::try_from(start).expect("the words list is under 4 GB"))
        .collect();
    List { text, lines }
});

/// Reads the list now, rather than on the first word asked about: call it
/// as a program starts, off its main thread.
pub fn warm_words() {
    LazyLock::force(&WORDS);
}

/// Whether English has this word, exactly as written and lowercased: by the
/// bundled dictionary list, or by the pronouncing table, whose words the
/// list alone doesn't hold (*mhm*, and abbreviations and names the list
/// missed) — both sources have names and abbreviations too (*saskatchewan*,
/// *vp*), and a made-up word mustn't look like them either. A word the
/// table gives two sayings for (*read*, *perfect*) is real all the same, so
/// an ambiguous reading counts too.
pub fn is_a_real_word(word: &str) -> bool {
    if WORDS.has(&word.to_lowercase()) {
        return true;
    }
    !matches!(crate::pronounce(word, crate::Accent::Us), crate::Pronounced::Unknown)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_listed_word_is_a_real_word() {
        assert!(is_a_real_word("table"));
        assert!(is_a_real_word("Table")); // the case doesn't matter
        assert!(!is_a_real_word("strimble"));
        assert!(!is_a_real_word("xqzt"));
    }

    #[test]
    fn words_the_pronouncing_table_alone_holds_are_real_words() {
        // A word the dictionary list doesn't have, the pronouncing table
        // does: it is a real word all the same.
        assert!(!WORDS.has("mhm"));
        assert!(is_a_real_word("mhm"), "in the pronouncing table");
    }

    #[test]
    fn real_words_the_table_and_lists_miss_are_found() {
        // The words the review of the placement's made-up word generator
        // found in its output (issue #16, review of 2026-11-17): real
        // words the pronouncing table and the level lists both miss.
        for word in [
            "exploiters",
            "draggers",
            "imagists",
            "appeaser",
            "subtractive",
            "colorist",
            "unhearing",
            "mammon",
            "weald",
            "douser",
            "lascar",
        ] {
            assert!(is_a_real_word(word), "{word} is a real word");
        }
    }

    #[test]
    fn the_list_holds_a_form_of_form_too() {
        assert!(is_a_real_word("appeaser"));
        assert!(is_a_real_word("appease"));
        assert!(is_a_real_word("douser"));
        assert!(is_a_real_word("douse"));
    }
}
