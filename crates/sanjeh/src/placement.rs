//! The placement test's engine: from a learner's answers, where their level
//! is, which item to give next, and when to stop. The design is in
//! `docs/placement.md`.
//!
//! Everything here is a pure function of its inputs: no data is needed, and
//! the only randomness is a seed the caller gives, so a test can be run again
//! and give the same questions.

/// Placement item bank parsing, validation, and reporting.
pub mod item_bank;

use serde::{Deserialize, Serialize};

use crate::levels::Level;
pub use crate::line::Skill;

/// One part of the test.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Task {
    /// Is this an English word? Yes or no.
    Vocabulary,
    /// Hear a line and write it down.
    Dictation,
    /// Say a line.
    Shadowing,
}

/// The content presented to the learner for one placement item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemContent {
    /// The text shown to the learner.
    pub text: String,

    /// An optional audio file path relative to the item bank.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio: Option<String>,

    /// Whether a vocabulary item contains a real English word.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_word: Option<bool>,
}

/// A question the learner can be given.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    /// Unique identifier within the item bank.
    pub id: String,

    /// The skill measured by the item.
    /// Vocabulary items do not belong to an individual skill.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skill: Option<Skill>,

    /// The kind of task presented to the learner.
    pub task: Task,

    /// The content presented to the learner.
    pub content: ItemContent,

    /// On the scale the measures use: A1 is 1, C2 is 6.
    pub difficulty: f64,

    /// How sharply the item separates learners below its difficulty
    /// from those above it.
    pub discrimination: f64,

    /// How many words are scored in the learner's answer.
    pub words: u32,

    /// Whether the difficulty has been calibrated from learner responses.
    pub calibrated: bool,

    /// Where the item content came from.
    pub source: String,

    /// The licence under which the content may be used.
    pub licence: String,
}

/// What the learner did with one item: `right` words of the `of` asked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answer {
    pub item: String,
    pub right: u32,
    pub of: u32,
}

/// Where the learner's level is: `theta` on the same scale as the item
/// difficulties, and its standard error `se` (how far it may be off).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Estimate {
    pub theta: f64,
    pub se: f64,
}

/// The items a test can draw from.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Bank {
    pub items: Vec<Item>,
}

impl Bank {
    /// The item with this id, if the bank has it.
    pub fn get(&self, id: &str) -> Option<&Item> {
        self.items.iter().find(|item| item.id == id)
    }
}

/// What is believed about the learner before any answer: a normal curve.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Prior {
    pub mean: f64,
    pub sd: f64,
}

impl Prior {
    /// Centred on `mean`, and wide (an SD of 1.2 levels, as the design
    /// says) so that a few answers can move the estimate a long way.
    pub fn centred_on(mean: f64) -> Prior {
        Prior { mean, sd: 1.2 }
    }
}

/// Why an estimate can't be made from what it was given.
#[derive(Debug, Clone, PartialEq)]
pub enum PlacementError {
    /// The prior's mean isn't finite, or its SD isn't positive and finite:
    /// every answer would weigh NaN and the level would be meaningless.
    BadPrior,
    /// An answer is for an item the bank doesn't have: a typo, or an answer
    /// from another version of the bank. Dropping it silently would lose it.
    UnknownItem(String),
    /// An item can't be scored: its difficulty or discrimination isn't finite,
    /// or its discrimination isn't positive. A fitted 2PL model can give one
    /// of these, and scoring it would give a meaningless level.
    BadItem(String),
}

/// When a part of the test stops: once the standard error is below `se`, or
/// after `most` items, and never before `fewest`, so one lucky answer can't
/// end it. The numbers are set from simulation.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StopRule {
    pub se: f64,
    pub fewest: usize,
    pub most: usize,
}

/// Where one level ends and the next begins: A1|A2, A2|B1, B1|B2, B2|C1,
/// C1|C2. Until learners with a known level have taken the test, they sit at
/// whole numbers, as `Level::of_rank` has them.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Cuts {
    pub between: [f64; 5],
}

impl Default for Cuts {
    fn default() -> Cuts {
        Cuts {
            between: [2.0, 3.0, 4.0, 5.0, 6.0],
        }
    }
}

impl Item {
    /// Whether the item can be scored: its difficulty and discrimination are
    /// finite, and its discrimination is positive. A negative one would turn
    /// the scoring upside down, and a NaN would make every weight NaN.
    fn is_usable(&self) -> bool {
        self.difficulty.is_finite() && self.discrimination.is_finite() && self.discrimination > 0.0
    }
    /// Probability that a learner of ability `theta` answers a word correctly.
    /// Uses 2-parameter logistic model (2PL).
    #[inline]
    pub fn p(&self, theta: f64) -> f64 {
        let z = self.discrimination * (theta - self.difficulty);
        1.0 / (1.0 + (-z).exp())
    }

    /// How much an answer to this item tells about a learner of ability
    /// `theta`: a² · p · (1 − p), the Fisher information of one chance to be
    /// right. It is highest where the odds are even (p = ½). The words of a
    /// line are not counted here: `estimate` already counts them, as that
    /// many trials, and choosing by them would favour a long line that is too
    /// hard over a shorter one at the learner's level.
    #[inline]
    pub fn information(&self, theta: f64) -> f64 {
        let p = self.p(theta);
        let a = self.discrimination;
        a * a * p * (1.0 - p)
    }
}

/// EAP (Expected A Posteriori) estimation over a grid of theta.
/// Grid of 121 points from -1.0 to 8.0 on the CEFR-lined scale with normal prior.
///
/// A prior whose mean isn't finite, or whose SD isn't positive and finite,
/// is refused with `PlacementError::BadPrior`. An answer for an item the
/// bank doesn't have is refused with `PlacementError::UnknownItem`, and one
/// for an item that can't be scored (see `PlacementError::BadItem`) with that
/// error. An answer with more words right than asked counts as all right.
pub fn estimate(answers: &[Answer], bank: &Bank, prior: Prior) -> Result<Estimate, PlacementError> {
    const GRID_SIZE: usize = 121;
    const MIN_THETA: f64 = -1.0;
    const MAX_THETA: f64 = 8.0;
    const STEP: f64 = (MAX_THETA - MIN_THETA) / ((GRID_SIZE - 1) as f64);

    let grid_thetas: [f64; GRID_SIZE] = std::array::from_fn(|i| MIN_THETA + (i as f64) * STEP);

    if !prior.mean.is_finite() || !(prior.sd.is_finite() && prior.sd > 0.0) {
        return Err(PlacementError::BadPrior);
    }

    // Each answer's item is looked up once, here, and not again for every
    // point of the grid: with a big bank that was most of the time spent.
    let mut counted: Vec<(&Item, f64, f64)> = Vec::with_capacity(answers.len());
    for answer in answers {
        let item = bank
            .get(&answer.item)
            .ok_or_else(|| PlacementError::UnknownItem(answer.item.clone()))?;
        if !item.is_usable() {
            return Err(PlacementError::BadItem(item.id.clone()));
        }
        let right = answer.right.min(answer.of);
        counted.push((item, right as f64, (answer.of - right) as f64));
    }

    let mut log_posteriors = [0.0; GRID_SIZE];
    let mut max_log_post = f64::NEG_INFINITY;

    for (i, &theta) in grid_thetas.iter().enumerate() {
        let z = (theta - prior.mean) / prior.sd;
        let log_prior = -0.5 * z * z;

        let mut log_lik = 0.0;
        for &(item, right, wrong) in &counted {
            let p = item.p(theta).clamp(1e-12, 1.0 - 1e-12);
            log_lik += right * p.ln() + wrong * (1.0 - p).ln();
        }

        let lp = log_prior + log_lik;
        log_posteriors[i] = lp;
        if lp > max_log_post {
            max_log_post = lp;
        }
    }

    let mut weights = [0.0; GRID_SIZE];
    let mut total_weight = 0.0;
    for (i, &lp) in log_posteriors.iter().enumerate() {
        let w = (lp - max_log_post).exp();
        weights[i] = w;
        total_weight += w;
    }

    let mut mean_theta = 0.0;
    for (i, &theta) in grid_thetas.iter().enumerate() {
        mean_theta += theta * (weights[i] / total_weight);
    }

    let mut var_theta = 0.0;
    for (i, &theta) in grid_thetas.iter().enumerate() {
        let diff = theta - mean_theta;
        var_theta += diff * diff * (weights[i] / total_weight);
    }

    Ok(Estimate {
        theta: mean_theta,
        se: var_theta.max(1e-6).sqrt(),
    })
}

/// Simple deterministic hash to pick an index with caller's seed (no hidden randomness).
fn pseudo_random_index(seed: u64, count: usize) -> usize {
    if count == 0 {
        return 0;
    }
    let mut z = seed.wrapping_add(0x9e3779b97f4a7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    ((z ^ (z >> 31)) as usize) % count
}

/// How many of the most informative items `next_item` draws from. The design
/// says "the best few" and doesn't fix a number: three is a starting value,
/// small enough that the test stays close to the most informative item and
/// big enough that learners aren't all given the same one. Simulation (#13)
/// is meant to set it, as it sets the stopping rule.
const BEST_FEW: usize = 3;

/// The most informative items at the current theta, one drawn from the best few
/// with the caller's seed.
///
/// How to use the seed: give the same `seed` for the whole test. The number of
/// items already taken is mixed into it here, so each item gets a fresh draw
/// and the same seed still gives the same test, item by item. Another seed
/// gives another test.
///
/// An item that can't be scored (see `Item::is_usable`) is never given, so a
/// bad item in the bank can't be chosen first.
pub fn next_item<'a>(bank: &'a Bank, now: Estimate, taken: &[String], part: Task, seed: u64) -> Option<&'a Item> {
    let mut candidates: Vec<(&Item, f64)> = bank
        .items
        .iter()
        .filter(|item| item.is_usable() && item.task == part && !taken.iter().any(|id| id == &item.id))
        .map(|item| (item, item.information(now.theta)))
        .collect();

    if candidates.is_empty() {
        return None;
    }

    candidates.sort_by(|a, b| b.1.total_cmp(&a.1));
    let pool_size = candidates.len().min(BEST_FEW);
    let draw = seed.wrapping_add((taken.len() as u64).wrapping_mul(0x9e3779b97f4a7c15));
    let chosen_idx = pseudo_random_index(draw, pool_size);
    Some(candidates[chosen_idx].0)
}

/// SE below a threshold, or the most items; never before the fewest.
pub fn finished(now: Estimate, asked: usize, rule: StopRule) -> bool {
    if asked < rule.fewest {
        return false;
    }
    if asked >= rule.most {
        return true;
    }
    now.se <= rule.se
}

/// The CEFR level a theta falls in.
pub fn level(theta: f64, cuts: Cuts) -> Level {
    if theta < cuts.between[0] {
        Level::A1
    } else if theta < cuts.between[1] {
        Level::A2
    } else if theta < cuts.between[2] {
        Level::B1
    } else if theta < cuts.between[3] {
        Level::B2
    } else if theta < cuts.between[4] {
        Level::C1
    } else {
        Level::C2
    }
}

/// The least the standard error of a practised estimate is allowed to fall
/// to. Without a floor, hundreds of practice answers shrink it to nothing
/// (the grid's step is 0.075, so it can't hold less) and a learner who
/// improves or slips would no longer move. It also decides how far one bad
/// session pulls a learner who has practised for months. 0.15 is twice the
/// grid's step and a starting value, not a measured one: simulation (#13) is
/// meant to set it, as it sets the stopping rule. A test pins the size of
/// that pull, so a change to the number is a visible one.
const MIN_SE: f64 = 0.15;

/// Keep a learner's estimate up to date from one answer to practice.
///
/// It is `estimate` with the current estimate as the prior and the one
/// answer, so it agrees with estimating from all the answers at once, within
/// a small tolerance, and a longer line moves the estimate further than a
/// short one. The result stays on `estimate`'s grid (-1 to 8), and its
/// standard error never falls below `MIN_SE`.
///
/// `answer` must be for `item`. An estimate whose `theta` or `se` isn't
/// finite is refused with `PlacementError::BadPrior`, and an item that can't
/// be scored with `PlacementError::BadItem`.
///
/// An app feeds it one practice answer at a time, starting from the estimate
/// of the placement test (or of a learner's last session):
///
/// ```
/// use sanjeh::placement::{
///     update, Answer, Estimate, Item, ItemContent, Skill, Task,
/// };
///
/// let line = Item {
///     id: "line-1".to_string(),
///     skill: Some(Skill::Ear),
///     task: Task::Dictation,
///     content: ItemContent {
///         text: "Can I get a coffee, please?".to_string(),
///         audio: Some("cv/0412.mp3".to_string()),
///         is_word: None,
///     },
///     difficulty: 3.0,
///     discrimination: 1.0,
///     words: 6,
///     calibrated: false,
///     source: "Example".to_string(),
///     licence: "CC0".to_string(),
/// };
/// let mut level = Estimate { theta: 3.0, se: 1.0 };
/// // The learner wrote down 5 of the line's 6 words.
/// let answer = Answer { item: "line-1".to_string(), right: 5, of: 6 };
/// level = update(level, &line, &answer).unwrap();
/// assert!(level.theta > 3.0);
/// assert!(level.se < 1.0);
/// ```
pub fn update(now: Estimate, item: &Item, answer: &Answer) -> Result<Estimate, PlacementError> {
    // The estimate is checked before anything else, so a NaN can't come back
    // as if it were a result.
    if !now.theta.is_finite() || !now.se.is_finite() || now.se <= 0.0 {
        return Err(PlacementError::BadPrior);
    }
    let bank = Bank {
        items: vec![item.clone()],
    };
    let prior = Prior {
        mean: now.theta,
        sd: now.se.max(MIN_SE),
    };
    let mut updated = estimate(std::slice::from_ref(answer), &bank, prior)?;
    updated.se = updated.se.max(MIN_SE);
    Ok(updated)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_test_item(
        id: impl Into<String>,
        skill: Option<Skill>,
        task: Task,
        difficulty: f64,
        discrimination: f64,
        words: u32,
    ) -> Item {
        let content = match task {
            Task::Vocabulary => ItemContent {
                text: "Is this a real word?".to_string(),
                audio: None,
                is_word: Some(true),
            },
            Task::Dictation => ItemContent {
                text: "Can I get a coffee?".to_string(),
                audio: Some("audio/test.mp3".to_string()),
                is_word: None,
            },
            Task::Shadowing => ItemContent {
                text: "Hello there!".to_string(),
                audio: None,
                is_word: None,
            },
        };

        Item {
            id: id.into(),
            skill,
            task,
            content,
            difficulty,
            discrimination,
            words,
            calibrated: false,
            source: "Test".to_string(),
            licence: "CC0".to_string(),
        }
    }

    fn sample_bank() -> Bank {
        let mut items = Vec::new();

        for i in 1..=20 {
            let difficulty = 1.0 + (i as f64) * 0.25;

            items.push(make_test_item(
                format!("item_{i}"),
                Some(Skill::Ear),
                Task::Dictation,
                difficulty,
                1.0,
                5,
            ));
        }

        Bank { items }
    }

    #[test]
    fn information_peaks_where_p_is_half() {
        let item = make_test_item("i1", Some(Skill::Ear), Task::Dictation, 3.0, 1.2, 1);
        let max_info = item.information(3.0);
        let info_lower = item.information(2.0);
        let info_higher = item.information(4.0);

        assert!(max_info > info_lower);
        assert!(max_info > info_higher);
        assert!((item.p(3.0) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn learner_who_gets_everything_right_climbs() {
        let bank = sample_bank();
        let prior = Prior::centred_on(3.0);

        let initial = estimate(&[], &bank, prior).unwrap();
        let answers = vec![
            Answer {
                item: "item_5".to_string(),
                right: 5,
                of: 5,
            },
            Answer {
                item: "item_8".to_string(),
                right: 5,
                of: 5,
            },
            Answer {
                item: "item_12".to_string(),
                right: 5,
                of: 5,
            },
        ];
        let after = estimate(&answers, &bank, prior).unwrap();

        assert!(after.theta > initial.theta);
    }

    #[test]
    fn learner_who_gets_everything_wrong_falls() {
        let bank = sample_bank();
        let prior = Prior::centred_on(3.0);

        let initial = estimate(&[], &bank, prior).unwrap();
        let answers = vec![
            Answer {
                item: "item_5".to_string(),
                right: 0,
                of: 5,
            },
            Answer {
                item: "item_8".to_string(),
                right: 0,
                of: 5,
            },
            Answer {
                item: "item_12".to_string(),
                right: 0,
                of: 5,
            },
        ];
        let after = estimate(&answers, &bank, prior).unwrap();

        assert!(after.theta < initial.theta);
    }

    #[test]
    fn se_shrinks_with_each_answer() {
        let bank = sample_bank();
        let prior = Prior::centred_on(3.0);

        let e0 = estimate(&[], &bank, prior).unwrap();
        let a1 = vec![Answer {
            item: "item_8".to_string(),
            right: 3,
            of: 5,
        }];
        let e1 = estimate(&a1, &bank, prior).unwrap();

        let a2 = vec![
            Answer {
                item: "item_8".to_string(),
                right: 3,
                of: 5,
            },
            Answer {
                item: "item_9".to_string(),
                right: 4,
                of: 5,
            },
        ];
        let e2 = estimate(&a2, &bank, prior).unwrap();

        assert!(e1.se < e0.se);
        assert!(e2.se < e1.se);
    }

    /// Runs a whole test on `bank`: after each answer the estimate is made
    /// again and the next item is asked for. The learner answers every word of
    /// an item right or every word wrong, by `learner`. Returns the ids of the
    /// items given, in order, and the last estimate.
    fn run_test(bank: &Bank, seed: u64, learner: impl Fn(&Item) -> bool, count: usize) -> (Vec<String>, Estimate) {
        let prior = Prior::centred_on(3.0);
        let mut answers: Vec<Answer> = Vec::new();
        let mut given: Vec<String> = Vec::new();
        for _ in 0..count {
            let now = estimate(&answers, bank, prior).unwrap();
            let Some(item) = next_item(bank, now, &given, Task::Dictation, seed) else {
                break;
            };
            answers.push(Answer {
                item: item.id.clone(),
                right: if learner(item) { item.words } else { 0 },
                of: item.words,
            });
            given.push(item.id.clone());
        }
        let last = estimate(&answers, bank, prior).unwrap();
        (given, last)
    }

    #[test]
    fn the_same_seed_gives_the_same_whole_test() {
        let bank = sample_bank();
        let learner = |item: &Item| item.difficulty < 4.0;
        let first = run_test(&bank, 42, learner, 10).0;
        let second = run_test(&bank, 42, learner, 10).0;
        assert_eq!(first, second);
    }

    #[test]
    fn other_seeds_give_other_tests() {
        let bank = sample_bank();
        let learner = |item: &Item| item.difficulty < 4.0;
        let mut tests = std::collections::HashSet::new();
        for seed in 0..100 {
            tests.insert(run_test(&bank, seed, learner, 8).0);
        }
        // With one draw for the whole test there were only three possible tests.
        assert!(tests.len() > 3, "only {} different tests from 100 seeds", tests.len());
    }

    #[test]
    fn every_answer_right_ends_at_the_top_and_every_answer_wrong_at_the_bottom() {
        let bank = sample_bank();
        let (_, top) = run_test(&bank, 1, |_| true, 15);
        let (_, bottom) = run_test(&bank, 1, |_| false, 15);
        assert_eq!(level(top.theta, Cuts::default()), Level::C2);
        assert_eq!(level(bottom.theta, Cuts::default()), Level::A1);
    }

    #[test]
    fn next_item_skips_taken_items_and_other_parts() {
        let mut bank = sample_bank();
        bank.items.push(make_test_item(
            "say_1",
            Some(Skill::Mouth),
            Task::Shadowing,
            3.0,
            1.0,
            5,
        ));
        let now = Estimate { theta: 3.0, se: 0.8 };

        // Only the part asked for is given.
        for seed in 0..50 {
            let item = next_item(&bank, now, &[], Task::Dictation, seed).unwrap();
            assert_eq!(item.task, Task::Dictation);
        }

        // An item already taken is not given again.
        let first = next_item(&bank, now, &[], Task::Dictation, 7).unwrap().id.clone();
        let taken = vec![first.clone()];
        for seed in 0..50 {
            let item = next_item(&bank, now, &taken, Task::Dictation, seed).unwrap();
            assert_ne!(item.id, first);
        }

        // Nothing is left when every item of the part is taken, or the part has none.
        let all: Vec<String> = bank
            .items
            .iter()
            .filter(|item| item.task == Task::Dictation)
            .map(|item| item.id.clone())
            .collect();
        assert!(next_item(&bank, now, &all, Task::Dictation, 1).is_none());
        assert!(next_item(&bank, now, &[], Task::Vocabulary, 1).is_none());
    }

    #[test]
    fn the_item_given_is_one_of_the_best_three() {
        let bank = sample_bank();
        let now = Estimate { theta: 3.0, se: 0.8 };
        let mut by_information: Vec<&Item> = bank.items.iter().collect();
        by_information.sort_by(|a, b| b.information(3.0).partial_cmp(&a.information(3.0)).unwrap());
        let best: Vec<&str> = by_information.iter().take(3).map(|item| item.id.as_str()).collect();
        for seed in 0..50 {
            let item = next_item(&bank, now, &[], Task::Dictation, seed).unwrap();
            assert!(best.contains(&item.id.as_str()));
        }
    }

    #[test]
    fn finished_waits_for_the_fewest_and_stops_at_the_most() {
        let rule = StopRule {
            se: 0.35,
            fewest: 4,
            most: 10,
        };
        let sure = Estimate { theta: 3.0, se: 0.1 };
        let unsure = Estimate { theta: 3.0, se: 0.9 };
        assert!(
            !finished(sure, 3, rule),
            "a sure estimate must still wait for the fewest"
        );
        assert!(finished(sure, 4, rule));
        assert!(!finished(unsure, 9, rule));
        assert!(
            finished(unsure, 10, rule),
            "the most must stop an estimate still unsure"
        );
    }

    #[test]
    fn a_level_begins_on_its_cut() {
        let cuts = Cuts::default();
        assert_eq!(level(2.0, cuts), Level::A2);
        assert_eq!(level(1.999, cuts), Level::A1);
        assert_eq!(level(6.0, cuts), Level::C2);
        assert_eq!(level(5.999, cuts), Level::C1);
        assert_eq!(level(0.5, cuts), Level::A1);
        assert_eq!(level(-3.0, cuts), Level::A1);
        assert_eq!(level(9.0, cuts), Level::C2);
    }

    #[test]
    fn a_bad_prior_is_refused() {
        let bank = sample_bank();
        let bad = [
            Prior { mean: 3.0, sd: 0.0 },
            Prior { mean: 3.0, sd: -1.0 },
            Prior {
                mean: 3.0,
                sd: f64::NAN,
            },
            Prior {
                mean: 3.0,
                sd: f64::INFINITY,
            },
            Prior {
                mean: f64::NAN,
                sd: 1.2,
            },
            Prior {
                mean: f64::INFINITY,
                sd: 1.2,
            },
        ];
        for prior in bad {
            assert_eq!(estimate(&[], &bank, prior), Err(PlacementError::BadPrior));
        }
    }

    #[test]
    fn an_answer_for_an_unknown_item_is_refused() {
        let bank = sample_bank();
        let answers = vec![Answer {
            item: "item_99".to_string(),
            right: 1,
            of: 1,
        }];
        assert_eq!(
            estimate(&answers, &bank, Prior::centred_on(3.0)),
            Err(PlacementError::UnknownItem("item_99".to_string()))
        );
    }

    #[test]
    fn more_words_right_than_asked_count_as_all_right() {
        let bank = sample_bank();
        let prior = Prior::centred_on(3.0);
        let too_many = vec![Answer {
            item: "item_8".to_string(),
            right: 50,
            of: 5,
        }];
        let all_right = vec![Answer {
            item: "item_8".to_string(),
            right: 5,
            of: 5,
        }];
        assert_eq!(
            estimate(&too_many, &bank, prior).unwrap(),
            estimate(&all_right, &bank, prior).unwrap()
        );
    }

    /// A line of `words` words at `difficulty`, for practice.
    fn practice_line(id: &str, difficulty: f64, words: u32) -> Item {
        make_test_item(id, Some(Skill::Ear), Task::Dictation, difficulty, 1.0, words)
    }

    /// An answer to `item` with `right` of its words right.
    fn answer_for(item: &Item, right: u32) -> Answer {
        Answer {
            item: item.id.clone(),
            right,
            of: item.words,
        }
    }

    #[test]
    fn update_climbs_on_better_than_expected() {
        let item = practice_line("i1", 3.0, 5);
        let now = Estimate { theta: 3.0, se: 0.5 };
        let updated = update(now, &item, &answer_for(&item, 5)).unwrap();
        assert!(updated.theta > now.theta);
        assert!(updated.se < now.se);
    }

    #[test]
    fn update_falls_on_worse_than_expected() {
        let item = practice_line("i1", 3.0, 5);
        let now = Estimate { theta: 3.0, se: 0.5 };
        let updated = update(now, &item, &answer_for(&item, 0)).unwrap();
        assert!(updated.theta < now.theta);
        assert!(updated.se < now.se);
    }

    #[test]
    fn update_with_no_words_asked_changes_almost_nothing() {
        let item = practice_line("i1", 3.0, 0);
        let now = Estimate { theta: 3.0, se: 0.5 };
        let nothing_asked = Answer {
            item: "i1".to_string(),
            right: 0,
            of: 0,
        };
        let updated = update(now, &item, &nothing_asked).unwrap();
        assert!((updated.theta - now.theta).abs() < 0.01);
        assert!((updated.se - now.se).abs() < 0.01);
    }

    #[test]
    fn update_refuses_what_it_cannot_use() {
        let item = practice_line("i1", 3.0, 5);
        let ans = answer_for(&item, 5);
        let bad_estimates = [
            Estimate {
                theta: f64::NAN,
                se: 0.5,
            },
            Estimate {
                theta: f64::INFINITY,
                se: 0.5,
            },
            Estimate {
                theta: 3.0,
                se: f64::NAN,
            },
            Estimate { theta: 3.0, se: 0.0 },
            Estimate { theta: 3.0, se: -1.0 },
        ];
        for now in bad_estimates {
            assert_eq!(update(now, &item, &ans), Err(PlacementError::BadPrior));
        }

        // With no words asked, a NaN used to come back as `Ok`.
        let nothing_asked = Answer {
            item: "i1".to_string(),
            right: 0,
            of: 0,
        };
        let nan = Estimate {
            theta: f64::NAN,
            se: 0.5,
        };
        assert_eq!(update(nan, &item, &nothing_asked), Err(PlacementError::BadPrior));

        // What `estimate` refuses, `update` refuses.
        let now = Estimate { theta: 3.0, se: 0.5 };
        let bad_item = Item {
            discrimination: 0.0,
            ..item.clone()
        };
        assert_eq!(
            update(now, &bad_item, &ans),
            Err(PlacementError::BadItem("i1".to_string()))
        );
        let other = Answer {
            item: "other".to_string(),
            right: 1,
            of: 1,
        };
        assert_eq!(
            update(now, &item, &other),
            Err(PlacementError::UnknownItem("other".to_string()))
        );
    }

    #[test]
    fn update_agrees_with_estimating_from_all_the_answers() {
        // Twenty six-word lines, from 3.0 to 4.4, with 2 to 5 words right.
        let items: Vec<Item> = (0..20)
            .map(|i| practice_line(&format!("line_{i}"), 3.0 + 1.4 * (i as f64) / 19.0, 6))
            .collect();
        let answers: Vec<Answer> = items
            .iter()
            .enumerate()
            .map(|(i, item)| answer_for(item, 2 + (i as u32) % 4))
            .collect();
        let bank = Bank { items: items.clone() };
        let prior = Prior::centred_on(3.0);
        let mut now = Estimate {
            theta: prior.mean,
            se: prior.sd,
        };
        for (k, (item, answer)) in items.iter().zip(&answers).enumerate() {
            now = update(now, item, answer).unwrap();
            let all = estimate(&answers[..=k], &bank, prior).unwrap();
            assert!(
                (now.theta - all.theta).abs() < 0.05,
                "after {} answers: update {:.3}, estimate {:.3}",
                k + 1,
                now.theta,
                all.theta
            );
            assert!(
                (now.se - all.se.max(MIN_SE)).abs() < 0.05,
                "after {} answers: update SE {:.3}, estimate SE {:.3}",
                k + 1,
                now.se,
                all.se
            );
        }
    }

    #[test]
    fn update_keeps_the_level_on_the_scale() {
        let top = practice_line("top", 6.0, 6);
        let bottom = practice_line("bottom", 1.0, 6);
        let mut high = Estimate { theta: 5.0, se: 0.5 };
        let mut low = Estimate { theta: 2.0, se: 0.5 };
        for _ in 0..300 {
            high = update(high, &top, &answer_for(&top, 6)).unwrap();
            low = update(low, &bottom, &answer_for(&bottom, 0)).unwrap();
            assert!((-1.0..=8.0).contains(&high.theta));
            assert!((-1.0..=8.0).contains(&low.theta));
        }
        assert_eq!(level(high.theta, Cuts::default()), Level::C2);
        assert_eq!(level(low.theta, Cuts::default()), Level::A1);
    }

    #[test]
    fn a_longer_line_moves_the_level_further() {
        let short = practice_line("short", 3.0, 1);
        let long = practice_line("long", 3.0, 12);
        let now = Estimate { theta: 3.0, se: 0.5 };
        let by_short = update(now, &short, &answer_for(&short, 1)).unwrap();
        let by_long = update(now, &long, &answer_for(&long, 12)).unwrap();
        assert!(by_long.theta > by_short.theta);
    }

    #[test]
    fn the_standard_error_shrinks_with_each_answer_down_to_its_floor() {
        let item = practice_line("i1", 3.0, 6);
        let mut now = Estimate { theta: 3.0, se: 1.2 };
        for _ in 0..500 {
            let next = update(now, &item, &answer_for(&item, 3)).unwrap();
            assert!(next.se <= now.se + 1e-9);
            now = next;
        }
        assert!((now.se - MIN_SE).abs() < 1e-9);
    }

    #[test]
    fn one_bad_session_pulls_a_practised_learner_a_known_distance() {
        let item = practice_line("i1", 4.0, 6);
        let mut now = Estimate { theta: 4.0, se: 1.2 };
        // 500 steady lines at the learner's level, half the words right.
        for _ in 0..500 {
            now = update(now, &item, &answer_for(&item, 3)).unwrap();
        }
        assert!((now.theta - 4.0).abs() < 0.1);
        // Then a bad session: ten lines with no word right. This pins how
        // far MIN_SE lets that pull a learner; change MIN_SE and this moves.
        for _ in 0..10 {
            now = update(now, &item, &answer_for(&item, 0)).unwrap();
        }
        assert!(
            now.theta > 3.3 && now.theta < 3.6,
            "a bad session took the level to {:.3}",
            now.theta
        );
    }

    /// Items that can't be scored: a fitted 2PL model can give one of these.
    fn unusable_items() -> Vec<Item> {
        let base = make_test_item("bad", Some(Skill::Ear), Task::Dictation, 3.0, 1.0, 5);
        vec![
            Item {
                difficulty: f64::NAN,
                ..base.clone()
            },
            Item {
                difficulty: f64::INFINITY,
                ..base.clone()
            },
            Item {
                discrimination: f64::NAN,
                ..base.clone()
            },
            Item {
                discrimination: 0.0,
                ..base.clone()
            },
            Item {
                discrimination: -1.0,
                ..base.clone()
            },
        ]
    }

    #[test]
    fn an_answer_for_a_bad_item_is_refused() {
        for bad in unusable_items() {
            let bank = Bank { items: vec![bad] };
            let answers = vec![Answer {
                item: "bad".to_string(),
                right: 5,
                of: 5,
            }];
            assert_eq!(
                estimate(&answers, &bank, Prior::centred_on(3.0)),
                Err(PlacementError::BadItem("bad".to_string()))
            );
        }
    }

    #[test]
    fn a_bad_item_is_never_given() {
        let now = Estimate { theta: 3.0, se: 0.8 };
        for bad in unusable_items() {
            let mut bank = sample_bank();
            bank.items.push(bad);
            for seed in 0..50 {
                let item = next_item(&bank, now, &[], Task::Dictation, seed).unwrap();
                assert_ne!(item.id, "bad");
            }
        }
        // A bank of nothing else gives nothing, and doesn't panic.
        let only_bad = Bank {
            items: unusable_items(),
        };
        assert!(next_item(&only_bad, now, &[], Task::Dictation, 1).is_none());
    }
}
