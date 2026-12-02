//! Made-up words that look and sound like English but are not: proat,
//! strimble — never xqzt, never a real word. The vocabulary yes/no part of
//! the placement (`docs/placement.md`, "Vocabulary yes/no") shows them
//! beside real words, so that answering yes to everything scores nothing.
//! In the spirit of Wuggy (Keuleers and Brysbaert, 2010): built from real
//! words' letter chunks, refused when the word is real by the dictionary
//! list or the pronouncing table (`words::is_a_real_word`), listed, one
//! change from a listed word, or whose base form is real, and matched to
//! real words' length and syllable count, band by band, so length gives
//! nothing away.
//!
//! The generator is built only from words the level lists grade
//! (`listed_level`), never the CMU table's names, places and abbreviations
//! (`saskatchewan`, `vp`, `mhm`): a learner would turn those down on looks
//! alone. A candidate is the head half of one listed word joined to the
//! tail half of another of the same length, each cut at a chunk boundary,
//! so neither word shows through (`ompilations`, `reliberate`). Length and
//! syllable count are drawn from a listed headword — the words the lists
//! grade as entries, not the inflected forms beside them, because the real
//! words a learner meets are headwords drawn by band — and a candidate is
//! kept only when its length and vowel runs match, so the output's spread
//! of lengths and syllables follows the headwords', not a flat pick over
//! 2–12. Candidates are generated lazily, so the count asked for is the
//! count returned no matter how many are refused.

use std::collections::HashSet;
use std::sync::LazyLock;

use crate::levels::{Level, base_forms, headword_level, listed_level};
use crate::pronounce::every_word;
use crate::words::is_a_real_word;

use super::Seed;

/// The listed words a made-up word is built from, sorted into bands by
/// letter length: `BANDS[5]` is every five-letter word the level lists
/// grade. A candidate joins the head half of one band's word to the tail
/// half of another of the same band, so it keeps English spelling and
/// sound patterns and neither word shows through. Only words the lists
/// have (`listed_level`), never the CMU table's surnames, places and
/// abbreviations (`diguglielmo`, `saskatchewan`, `vp`, `mhm`): the lists'
/// only rude word is *damn*. Plain `a` to `z` words of two to twelve
/// letters: what a made-up word should look like.
static BANDS: LazyLock<Vec<Vec<&'static str>>> = LazyLock::new(|| {
    let mut bands = vec![Vec::new(); 13];
    for (word, _, _) in every_word() {
        if (2..=12).contains(&word.len())
            && word.bytes().all(|byte| byte.is_ascii_lowercase())
            && listed_level(word).is_some()
        {
            bands[word.len()].push(word);
        }
    }
    bands
});

/// The listed headwords — the words the lists grade as entries, not the
/// inflected forms beside them (`ads`, `got`, `men` are forms of `ad`,
/// `get`, `man`) — as one flat list, for picking a source word by
/// real-word weight: a random source word's length and vowel runs are the
/// band and syllable count a candidate must match, so the output's spread
/// of lengths and syllables follows the headwords'. The real words beside
/// a made-up one are headwords drawn by band, and the listed forms are
/// half inflections that skew long — a 3–5-letter word is about twice as
/// common among headwords as among the forms — so drawing from the forms
/// made short words several times rarer than the learner's eye expects.
/// Every headword in `BANDS` of three letters and up, in band order — no
/// two-letter word. A two-letter candidate the join can build is a vowel
/// head on a consonant tail (*a* + *x*), and every such join is refused —
/// itself real (*ax*, *ox*) or one change from a common word (*af* beside
/// *at*) — so the band could be drawn all day and yield nothing, and
/// drawing it would only burn retries;
/// `every_two_letter_join_is_refused` holds that line.
static LISTED: LazyLock<Vec<&'static str>> = LazyLock::new(|| {
    BANDS
        .iter()
        .flatten()
        .copied()
        .filter(|word| word.len() >= 3 && headword_level(word).is_some())
        .collect()
});

/// The vowel letters, for counting vowel runs (a cheap stand-in for
/// syllables) and for refusing a word with no vowel at all.
const VOWEL_LETTERS: &[u8] = b"aeiouy";

/// Offensive substrings to refuse: a short list of the parts rude words
/// share, so a test of fifteen to twenty words is not every sixth one
/// vulgar. The list is small on purpose, so it doesn't read like a slur
/// roll, and checked over thousands of words in `no_word_is_offensive`.
/// Narrowed where a bare short string would catch real words (`ass` would
/// catch *class*, *glass*): `assb`/`assh`/`assw` catch the rude compounds
/// without catching those.
const OFFENSIVE: &[&str] = &[
    "arse", "assb", "assh", "assw", "boob", "cock", "crap", "cunt", "dick", "fagg", "fuck", "jizz", "kike", "nigg",
    "rape", "shit", "slut", "spic", "tits", "twat", "wank", "fag", "coon", "wog", "tard", "fuc", "nig", "dik", "clit",
];

/// A made-up word must not be a word — by the dictionary list or the
/// pronouncing table (`is_a_real_word`) — must not be one change from a
/// listed word, must not have a real base form, must have a vowel, and must
/// not show an offensive substring. Built from the lists' own forms
/// (`listed_level`), so a near-word at any level — *reliberate* (deliberate,
/// B2), *hircing* (hiring, A2) — is caught, not only A1 and A2.
pub fn is_refused(word: &str) -> bool {
    if is_a_real_word(word) || listed_level(word).is_some() {
        return true;
    }
    if word.bytes().all(|byte| !VOWEL_LETTERS.contains(&byte)) {
        return true; // no vowel: *mhmw*, *vpk*, *gpsk*
    }
    if OFFENSIVE.iter().any(|bad| word.contains(bad)) {
        return true;
    }
    if one_change_from_a_listed_word(word) {
        return true;
    }
    // Inflected real words get through both the table and the list:
    // *proddings* (prodding), *dippiest* (dippy), *appeaser* (appease),
    // *exploiters* (exploiter, then exploit). `levels::base_forms` undoes
    // one ending at a time, so walk two levels down, refusing any form
    // that is real or listed.
    for form in base_forms(word) {
        if is_a_real_word(&form) || listed_level(&form).is_some() {
            return true;
        }
        for base in base_forms(&form) {
            if is_a_real_word(&base) || listed_level(&base).is_some() {
                return true;
            }
        }
    }
    false
}

/// Whether the word is one *change* — a letter replaced, added, dropped, or
/// two neighbouring letters swapped — from some listed word. Generates each
/// one-change variant of the candidate and looks it up with
/// `listed_level`, so the lists' own forms do the work and `COMMON` and
/// `one_change_apart` are not needed. Replaces a scan of every listed word
/// (15,779 of them) with about 300 lookups for a ten-letter candidate.
///
/// A word of four letters or fewer is refused only near a *common* word —
/// A1 or A2, what #16 asks for ("one letter from a common word"). The
/// dictionary is dense at the bottom: every three-letter string is one
/// change from some listed word, so the check at every level left no
/// three-letter candidate alive, and 9,000 words held none. Near a common
/// word a short candidate still reads as that word (*batn* beside *bath*),
/// which is what the refusal is for; near a rare one there is nothing a
/// learner would take it for. Longer words are refused near any listed
/// word, where candidates are plenty.
fn one_change_from_a_listed_word(word: &str) -> bool {
    let common_only = word.len() <= 4;
    let near = |variant: &str| match listed_level(variant) {
        Some(level) => !common_only || level <= Level::A2,
        None => false,
    };
    let letters: Vec<char> = word.chars().collect();
    let len = letters.len();
    // One letter replaced: *tabel* → *table*.
    for at in 0..len {
        let mut variant = letters.clone();
        for c in 'a'..='z' {
            if c == letters[at] {
                continue;
            }
            variant[at] = c;
            if near(&variant.iter().collect::<String>()) {
                return true;
            }
        }
    }
    // One letter added: *table* → *tables*.
    for at in 0..=len {
        for c in 'a'..='z' {
            let mut variant = letters.clone();
            variant.insert(at, c);
            if near(&variant.iter().collect::<String>()) {
                return true;
            }
        }
    }
    // One letter dropped: *blick* → *lick*.
    for at in 0..len {
        let mut variant = letters.clone();
        variant.remove(at);
        if near(&variant.iter().collect::<String>()) {
            return true;
        }
    }
    // Two neighbouring letters swapped: *tabel* → *table*.
    for at in 0..len.saturating_sub(1) {
        if letters[at] == letters[at + 1] {
            continue;
        }
        let mut variant = letters.clone();
        variant.swap(at, at + 1);
        if near(&variant.iter().collect::<String>()) {
            return true;
        }
    }
    false
}

/// A word's vowel runs: each maximal run of vowels is one syllable, as a
/// cheap stand-in for the pronouncing table's syllable count. *table* → 2
/// (*a*, *e* — the *e* is silent but the run counts), *blick* → 1, *strimble*
/// → 2 (*i* and *e*). Used both to cut a word into chunks and to match a
/// candidate's syllable count to a real word's.
fn vowel_runs(word: &str) -> usize {
    let bytes = word.as_bytes();
    let mut runs = 0;
    let mut in_run = false;
    for &byte in bytes {
        if VOWEL_LETTERS.contains(&byte) {
            if !in_run {
                runs += 1;
                in_run = true;
            }
        } else {
            in_run = false;
        }
    }
    runs
}

/// A word's chunks, cut after each run of vowels: *table* → *ta*, *ble*.
/// A made-up word is the head half of one real word's chunks joined to the
/// tail half of another's, each cut at a chunk boundary, so it keeps
/// English spelling patterns and neither word shows through. Consonants
/// after the last vowel are a chunk of their own (*blick* → *bli*, *ck*).
fn chunks(word: &str) -> Vec<&str> {
    let bytes = word.as_bytes();
    let mut out = Vec::new();
    let mut start = 0;
    let mut at = 0;
    while at < bytes.len() {
        if VOWEL_LETTERS.contains(&bytes[at]) {
            while at < bytes.len() && VOWEL_LETTERS.contains(&bytes[at]) {
                at += 1;
            }
            out.push(&word[start..at]);
            start = at;
        } else {
            at += 1;
        }
    }
    if start < word.len() {
        // trailing consonants: *blick*'s *ck*
        out.push(&word[start..]);
    }
    out
}

/// `n` made-up words, the same for the same seed. Generated lazily, so the
/// count asked for is the count returned no matter how many candidates the
/// filters refuse. `candidate` returns a word that already passes every
/// filter (length, syllables, real, listed, one-change, base forms,
/// vowel-less, offensive); here only the duplicate check remains, so the
/// output's length and syllable spread follows the source words' — the
/// listed headwords' — not whichever band happens to pass.
pub fn made_up_words(n: usize, seed: u64) -> Vec<String> {
    if n == 0 {
        return Vec::new();
    }
    let mut seed = Seed(seed);
    let mut seen: HashSet<String> = HashSet::new();
    std::iter::from_fn(|| {
        // `candidate` may return a word already given (the seed's space is
        // large, so this is rare); a bound guards against a pathological
        // seed. Far more tries than any n needs; a test would catch a
        // shortfall.
        for _ in 0..10_000 {
            let Some(word) = candidate(&mut seed) else {
                continue;
            };
            if seen.insert(word.clone()) {
                return Some(word);
            }
        }
        None
    })
    .take(n)
    .collect()
}

/// One made-up candidate, fully filtered, in the order the seed gives it.
/// Pick a source word by real-word weight (a random listed headword), so
/// its length is the band and its vowel runs are the syllable count to
/// match; pick two words of that band; find a split of `a`'s chunks (a
/// head) and a split of `b`'s chunks (a tail) whose lengths add up to the
/// band's length, each cut at a chunk boundary; keep the candidate only
/// when its vowel runs are within one of the source's (exact when the
/// source has one run) and it passes `is_refused`. Returning a fully
/// filtered word (not just length- and syllable-matched) keeps the
/// output's spread on the source words' spread: when `is_refused` was in
/// the caller, a refused candidate threw the band away and the caller drew
/// a new source word, so short bands (four letters, where the one-change
/// refusal passes only a fiftieth of candidates) all but vanished.
///
/// The two-letter band is never drawn: `LISTED` holds no two-letter
/// headwords, because a two-letter join — a vowel head on a consonant
/// tail, all the band can build — is always itself a real word or one
/// change from a common one. The shortest band a source word can ask for
/// is three letters, and the spread test compares three letters and up,
/// stated rather than hidden.
fn candidate(seed: &mut Seed) -> Option<String> {
    let total = LISTED.len() as u64;
    if total == 0 {
        return None;
    }
    let source = LISTED[(seed.next() % total) as usize];
    let band_len = source.len();
    let source_runs = vowel_runs(source);
    let band = &BANDS[band_len];
    if band.len() < 2 {
        return None;
    }
    // Short bands sit where the dictionary is dense: over the review
    // harness, a three-letter draw succeeded about one time in four at a
    // hundred retries — leaving the band at a quarter of the headwords'
    // share — and about seven times in ten at a thousand. The work per
    // accepted word is about one over the pass rate either way; it just
    // sits in one attempt instead of being spread across redraws. Longer
    // bands pass often enough that a hundred retries almost never bind.
    let tries = if band_len <= 4 { 1_000 } else { 100 };
    for _ in 0..tries {
        let a = band[(seed.next() % band.len() as u64) as usize];
        let b = band[(seed.next() % band.len() as u64) as usize];
        if a == b {
            continue;
        }
        let a_chunks = chunks(a);
        let b_chunks = chunks(b);
        if a_chunks.len() < 2 || b_chunks.len() < 2 {
            continue;
        }
        // Each (split_a, split_b) pair is a head from `a` (its first
        // `split_a` chunks) and a tail from `b` (its last chunks from
        // `split_b` onward), each cut at a chunk boundary. Find every pair
        // whose head and tail lengths add up to the band's length, so the
        // candidate is the band's length by construction; then pick one at
        // random, so the join varies and neither word shows through.
        let mut options: Vec<(usize, usize)> = Vec::new();
        for split_a in 1..a_chunks.len() {
            let head_len: usize = a_chunks[..split_a].iter().map(|c| c.len()).sum();
            for split_b in 1..b_chunks.len() {
                let tail_len: usize = b_chunks[split_b..].iter().map(|c| c.len()).sum();
                if head_len + tail_len == band_len {
                    options.push((split_a, split_b));
                }
            }
        }
        if options.is_empty() {
            continue;
        }
        let (split_a, split_b) = options[(seed.next() % options.len() as u64) as usize];
        let head: String = a_chunks[..split_a].join("");
        let tail: String = b_chunks[split_b..].join("");
        let word: String = format!("{head}{tail}");
        // The length is the band's by construction; the syllable count
        // (vowel runs) must be within one of the source's, so the output's
        // spread of syllables follows the headwords'. Within one, not
        // exact, so enough candidates pass — except when the source has
        // one run: then the candidate must have one too. A one-run source
        // that takes a two-run candidate halved the one-run words in the
        // output; a one-run word is one join away (a head's vowel run, a
        // consonant tail: *bla* + *nk*), so exact costs little there. Two
        // runs and up stay within one, where the shares follow anyway.
        let runs = vowel_runs(&word) as isize;
        let too_far = if source_runs == 1 {
            runs != 1
        } else {
            (runs - source_runs as isize).abs() > 1
        };
        if too_far {
            continue;
        }
        // The full refusal check: real, listed, one change from a listed
        // word, a real base form, vowel-less, or offensive. Checked here,
        // in the retry loop over the same band, so a refused candidate
        // doesn't throw the band away.
        if is_refused(&word) {
            continue;
        }
        return Some(word);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_seed_gives_the_same_words() {
        assert_eq!(made_up_words(50, 1), made_up_words(50, 1));
    }

    #[test]
    fn a_different_seed_gives_other_words() {
        assert_ne!(made_up_words(50, 1), made_up_words(50, 2));
    }

    #[test]
    fn vowel_runs_count_maximal_vowel_sequences() {
        assert_eq!(vowel_runs("table"), 2);
        assert_eq!(vowel_runs("blick"), 1);
        assert_eq!(vowel_runs("strimble"), 2); // i and e, two runs
        assert_eq!(vowel_runs("beautiful"), 3); // eau, u, i — three runs
        assert_eq!(vowel_runs("mhmw"), 0);
    }

    #[test]
    fn chunks_cut_after_vowel_runs() {
        assert_eq!(chunks("table"), vec!["ta", "ble"]);
        assert_eq!(chunks("blick"), vec!["bli", "ck"]);
        assert_eq!(chunks("strimble"), vec!["stri", "mble"]);
    }

    #[test]
    fn the_filters_refuse_words_near_words_and_base_forms() {
        assert!(is_refused("table")); // a real word
        assert!(is_refused("tabel")); // one change from a listed word
        assert!(is_refused("proddings")); // base form prodding is real
        assert!(is_refused("dippiest")); // base form dippy is real
        assert!(is_refused("mhmw")); // no vowel
        assert!(is_refused("pellshitting")); // offensive substring
        assert!(!is_refused("strimble")); // far from every listed word
    }

    #[test]
    fn a_short_word_is_refused_only_near_a_common_word() {
        assert!(is_refused("batn")); // one change from *bath*, A2
        assert!(is_refused("catt")); // one change from *cats*, A1
        assert!(!is_refused("zuko")); // no common word one change away
    }

    /// The two-letter band can build only a vowel head on a consonant tail
    /// (*a* + *x*), and every such join is refused — itself a real word
    /// (*ax*, *ox*) or one change from a common one (*af* beside *at*, *ip*
    /// beside *it*). This is why `LISTED` holds no two-letter headwords and
    /// why the length-spread test starts at three letters: the band could
    /// be drawn all day and yield nothing. Strings the join cannot build
    /// (*ej*) do survive the refusal, but no candidate is ever one of them.
    #[test]
    fn every_two_letter_join_is_refused() {
        let mut heads = Vec::new();
        let mut tails = Vec::new();
        for word in BANDS[2].iter() {
            let cs = chunks(word);
            if cs.len() >= 2 {
                heads.push(cs[0]);
                tails.push(cs[cs.len() - 1]);
            }
        }
        for head in &heads {
            for tail in &tails {
                let word = format!("{head}{tail}");
                assert!(is_refused(&word), "{word} survives the refusal");
            }
        }
    }

    #[test]
    fn bands_hold_only_listed_words() {
        for band in BANDS.iter().skip(2).take(11) {
            for word in band {
                assert!(listed_level(word).is_some(), "{word} is not in the lists");
            }
        }
        for len in 2..=12 {
            assert!(!BANDS[len].is_empty(), "no listed words of {len} letters");
        }
    }

    #[test]
    fn as_many_as_asked_even_when_n_is_large() {
        assert!(made_up_words(0, 1).is_empty());
        for n in [1, 5, 50, 200] {
            assert_eq!(made_up_words(n, 1).len(), n, "asked for {n}");
        }
        for seed in 1..=3 {
            assert_eq!(made_up_words(200, seed).len(), 200, "seed {seed}");
        }
    }

    /// The output's length spread follows the listed headwords', band by
    /// band, so length gives nothing away. Each length's share of the
    /// output is within half of its own size of its share of `LISTED` —
    /// relative, not absolute, so a band can't vanish without failing: an
    /// absolute five points passed while the three-letter band sat at zero
    /// over 9,000 words. Two letters are not compared, because `LISTED`
    /// holds no two-letter headwords — every join the two-letter band can
    /// build is itself real or one change from a common word
    /// (`every_two_letter_join_is_refused`) — so the shortest source band
    /// is three letters. With 1,800 words over six seeds, the variance is
    /// small.
    #[test]
    fn lengths_follow_the_lists_spread() {
        let mut listed = [0usize; 13];
        for word in LISTED.iter() {
            listed[word.len()] += 1;
        }
        let listed_total = LISTED.len() as f64;
        let mut made = [0usize; 13];
        let words: Vec<String> = (1..=6).flat_map(|seed| made_up_words(300, seed)).collect();
        for word in &words {
            made[word.len()] += 1;
        }
        let made_total = words.len() as f64;
        for len in 3..=12 {
            let listed_share = listed[len] as f64 / listed_total;
            let made_share = made[len] as f64 / made_total;
            let listed_pct = listed_share * 100.0;
            let made_pct = made_share * 100.0;
            assert!(
                (made_share - listed_share).abs() <= listed_share / 2.0,
                "length {len}: made-up {made_pct:.1}% vs headwords {listed_pct:.1}%"
            );
        }
    }

    /// The output's syllable spread (vowel runs, a cheap stand-in) follows
    /// the listed headwords', so syllable count gives nothing away either.
    /// Each run count's share of the output is within eight percentage
    /// points of its share of `LISTED`; the wider tolerance covers the
    /// ±1-run acceptance in `candidate` for sources of two runs and up — a
    /// two-run source may take a one-run or three-run candidate, which
    /// lifts the one-run share and dips the two-run. A one-run source
    /// takes a one-run candidate exactly, so the one-run words it asks for
    /// are always there.
    #[test]
    fn syllables_follow_the_lists_spread() {
        let mut listed = [0usize; 8];
        for word in LISTED.iter() {
            let runs = vowel_runs(word).min(7);
            listed[runs] += 1;
        }
        let listed_total = LISTED.len() as f64;
        let mut made = [0usize; 8];
        let words: Vec<String> = (1..=6).flat_map(|seed| made_up_words(300, seed)).collect();
        for word in &words {
            let runs = vowel_runs(word).min(7);
            made[runs] += 1;
        }
        let made_total = words.len() as f64;
        for runs in 1..=6 {
            let listed_share = listed[runs] as f64 / listed_total;
            let made_share = made[runs] as f64 / made_total;
            let listed_pct = listed_share * 100.0;
            let made_pct = made_share * 100.0;
            assert!(
                (made_share - listed_share).abs() <= 0.08,
                "runs {runs}: made-up {made_pct:.1}% vs headwords {listed_pct:.1}%"
            );
        }
    }
}
