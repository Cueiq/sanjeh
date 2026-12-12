# Placement: a learner's level for listening and speaking

*Status: design, 2026-12-02. The engine (`estimate`, `next_item`,
`finished` and `level`) and the practice update (`update`) are built,
in `crates/sanjeh/src/placement.rs`. The item-bank data model,
JSONL parser, validator and `placement check` command are also
implemented. The remaining work is tracked in
[The work](#the-work).*

## Goal

Tell, in about five minutes, a learner's level of English for **listening**
(the *ear*: understanding and writing down what is said) and for
**speaking** (the *mouth*: saying it), each to **within one CEFR level** —
and keep that estimate up to date as they practise.

**Not goals**: a certificate, reading or writing levels (a later measure may
add them), or anything that needs a model at run time beyond what Sanjeh's
other measures already use. A placement is a starting point for choosing
material, not a judgement of the learner, and must be easy to redo.

## What a level is here

Each skill has its own **ability**, θ, a number on a logit scale: a learner
at θ gets an item of difficulty *b* right with chance

```text
P(right) = 1 / (1 + e^-(a·(θ − b)))
```

where *a* (discrimination) says how sharply the item separates learners
below and above it (the two-parameter logistic model; with every *a* = 1 it
is the Rasch model). θ maps to a CEFR level by **cut-off points**
([Mapping to CEFR](#mapping-to-cefr)). The ear and the mouth are separate
abilities: a learner often understands far more than they can say.

The scale of θ is chosen so that it lines up with the scale `line` already
measures on (A1 = 1 … C2 = 6): an item's difficulty can start from its
measured level, and a learner's θ is directly comparable with a line's.

## The test

Three short parts, about five minutes in all:

| Part | Task | Items | Time | Tells |
|---|---|---|---|---|
| Vocabulary | *Is this an English word?* yes/no, real words and made-up ones | 30–40 | ~1.5 min | a quick, strong first estimate of overall level: the prior for both skills |
| Listening | hear a short line, write it down | 6–12, adaptive | ~2 min | the ear |
| Speaking | say a short line, read or after hearing it | 4–8, adaptive | ~1.5 min | the mouth |

A learner may skip speaking (no microphone, a quiet room): the mouth then
starts from the vocabulary and listening estimate, with a wide uncertainty
that practise narrows.

### Vocabulary yes/no

The fastest strong signal of level known: learners say which strings are
English words. Real words are drawn by **frequency band**; **made-up words**
(about one for every two real ones) that look and sound like English keep it
honest, since saying *yes* to everything scores nothing. Scored with a
correction for guessing (the Δm or ISDT scores of Huibregtse, Admiraal and
Meara, 2002), as LexTALE does (Lemhöfer and Broersma, 2012). Its result is
the **prior** for both skills, not a skill of its own.

Made-up words must follow English sound and spelling patterns and must not
be words — a generator in the spirit of Wuggy (Keuleers and Brysbaert, 2010),
checked against the pronouncing table and the word lists.

### Listening items

A line from **openly licensed audio** (Common Voice, Tatoeba), heard once or
twice, written down. Score: the share of its words caught, by the caller's
answer matching. A line is many small chances to be right, so it is treated
as one Bernoulli trial per word, all at the line's difficulty — more
information per item than a single right/wrong.

An item's difficulty **starts** from `line`'s ear level for it and is
replaced by its calibrated difficulty once enough learners have answered it
([Calibration](#calibration)).

### Speaking items

A short line, said after hearing it (or read, for the shortest test). Score:
the share of words a speech recogniser hears (a first, rough measure); later,
rhythm, intonation and sounds ([#9](https://github.com/Cueiq/sanjeh/issues/9)).
Difficulty starts from `line`'s mouth level.

## Estimating the level

After each answer, θ is estimated by **expected a posteriori** (EAP; Bock
and Mislevy, 1982): the mean of the posterior over a grid of θ values, with
its standard error (SE). The prior is normal: centred on the vocabulary
result (or on a level the learner says they have), wide enough (SD ≈ 1.2
levels) that a few answers can move it a long way. EAP, unlike maximum
likelihood, gives an estimate after a run of all-right or all-wrong answers.

## Choosing the next item

The next item is the one with the most **Fisher information** at the
current θ — the item the learner has about even odds of getting right —
among items of the part being given, not yet taken. To keep the most
informative items from being shown to everyone, it is drawn at random from
the best few (*randomesque*, Kingsbury and Zara, 1989), with a **seed the
caller gives**, so a test is reproducible: Sanjeh itself never uses hidden
randomness.

## Stopping

A part stops when the SE of its θ falls below about 0.35 (roughly a third of
a level), or after its most items; never before its fewest, so one lucky
answer can't end it. All three numbers are parameters, set from simulation
([Validation](#validation)).

## The item bank

Placement items are stored as a bank: a directory containing an
`items.jsonl` file, a `card.md` file describing the bank, and any
referenced content files such as audio.

A bank has this structure:

```text
my-bank/
├── items.jsonl
├── card.md
└── cv/
    ├── 0412.mp3
    └── 0413.mp3
```

### Item format

`items.jsonl` is a JSON Lines (JSONL) file. Each line contains one
complete JSON object describing one item. Items are not wrapped in a
JSON array. Blank lines, including whitespace-only lines, are ignored.

For example:

```jsonl
{"id":"vocab-apple-001","task":"vocabulary","content":{"text":"apple","is_word":true},"words":1,"difficulty":1.5,"discrimination":1.0,"calibrated":false,"source":"Example word list","licence":"CC0"}
{"id":"listen-cv-0412","skill":"ear","task":"dictation","content":{"text":"Can I get a coffee, please?","audio":"cv/0412.mp3"},"words":6,"difficulty":3.4,"discrimination":1.0,"calibrated":false,"source":"Common Voice","licence":"CC0"}
{"id":"speak-001","skill":"mouth","task":"shadowing","content":{"text":"Hello there!"},"words":2,"difficulty":3.0,"discrimination":1.0,"calibrated":false,"source":"Original text","licence":"CC0"}
```

The fields are:

| Field | Type | Meaning |
|---|---|---|
| `id` | string | A unique identifier for the item within the bank. |
| `skill` | optional enum string | The skill being measured: `ear` or `mouth`. Omitted for vocabulary items. |
| `task` | enum string | The task type: `vocabulary`, `dictation`, or `shadowing`. |
| `content.text` | string | The text presented to the learner. |
| `content.audio` | optional string | An audio file path relative to the bank directory. |
| `content.is_word` | optional boolean | For `vocabulary` items, whether the text is a real English word. |
| `words` | positive unsigned integer (`u32`) | The number of words on which the answer is scored. Must be greater than zero. |
| `difficulty` | number (`f64`) | The item's difficulty on the scale A1 = 1 through C2 = 6. |
| `discrimination` | number (`f64`) | The item's finite, positive discrimination parameter, *a*, in the two-parameter logistic model. |
| `calibrated` | boolean | Whether the difficulty comes from learners' answers (`true`) or is a starting estimate (`false`). |
| `source` | string | Where the item content came from. |
| `licence` | string | The licence under which the content may be used. |

All top-level item fields are required except `skill`, which is
optional. The `content.text` field is required, while
`content.audio` and `content.is_word` are optional in the data format.

Unknown fields are rejected in both item objects and their
nested `content` objects. Misspelled field names therefore
produce JSON parsing errors instead of being silently ignored.

A `vocabulary` item must specify `is_word`. Both `true` and `false`
are valid values: made-up words are an intentional part of the vocabulary
test. Vocabulary items do not belong to an individual skill, so the
`skill` field is omitted.

A `dictation` item must provide a non-empty audio reference.
A `shadowing` item may have audio or may rely on its text alone.

The checker enforces the following skill-task combinations:
vocabulary items must omit `skill`, dictation items must use `ear`,
and shadowing items must use `mouth`.

Every item must have at least one scored word (`words` must be
greater than zero).


### Audio paths

Audio paths must be relative to the bank directory. Absolute paths
and paths containing parent-directory components (`..`) are rejected.

For example, an item with:

```json
"audio": "cv/0412.mp3"
```

refers to:

```text
my-bank/cv/0412.mp3
```

The checker verifies that every non-empty audio reference points
to a regular file that can be opened and from which at least one
byte can be read.

Missing or empty audio files are reported as `MissingAudio` issues.
Directories, permission errors, and other file access or read
failures are reported as `UnreadableAudio` issues.
Invalid absolute or parent-directory paths are reported as
`InvalidAudioPath` issues.

Audio-related issues do not stop the bank check. The checker
continues validating the remaining items and includes all found
issues in its report.

The checker does not verify that symbolic-link targets remain
inside the bank directory.

The checker does not decode or validate the actual audio format.
Audio files are expected to contain valid audio in the format
required by the application.

### Difficulty scale

Difficulty is a number on the same scale used by Sanjeh's other
measures: A1 = 1 through C2 = 6.

The levels are assigned to these bands:

| Level | Difficulty |
|---|---|
| A1 | 1.0 up to, but not including, 2.0 |
| A2 | 2.0 up to, but not including, 3.0 |
| B1 | 3.0 up to, but not including, 4.0 |
| B2 | 4.0 up to, but not including, 5.0 |
| C1 | 5.0 up to, but not including, 6.0 |
| C2 | 6.0 |

An uncalibrated starting difficulty (`calibrated: false`) must
be finite and within the range 1.0–6.0. A calibrated difficulty
(`calibrated: true`) must be finite but is not restricted to
this range, since calibration may place items beyond the CEFR
endpoints.

`calibrated: false` means the difficulty is a starting estimate,
for example from another Sanjeh measure, rather than an estimate
based on learners' answers. Once enough learners have answered
the item, its difficulty and discrimination can be estimated from
their answers and the item can be marked calibrated.

### The bank card

Every bank must contain a `card.md` file. It is the human-readable
description of the bank and its contents.

The checker requires the file to exist and be readable as UTF-8.
The current format does not impose a machine-readable schema on
the card's contents.

Only openly licensed content goes in a public bank. The checker
verifies that the `licence` field is not empty; it does not
determine whether the stated licence actually grants the required
rights.

### Checking a bank

Run the placement checker from the repository root:

```bash
cargo run -p sanjeh -- placement check path/to/my-bank
```

The checker reads `items.jsonl`, checks `card.md`, validates the
items, checks referenced audio files, and prints counts by skill,
task and difficulty band.

It reports these problems:

- Duplicate item identifiers.
- Missing or empty licence fields.
- Empty item text.
- A missing `is_word` value on a `vocabulary` item.
- A missing audio reference on a `dictation` item.
- Missing or empty referenced audio files.
- Non-finite difficulty values, or uncalibrated difficulty outside 1.0–6.0.
- Non-finite or non-positive discrimination values.
- A skill-task combination that does not match the placement design.
- An item with zero scored words.
- Absolute audio paths or paths containing `..`.
- Audio references that point to directories or unreadable files.
- A missing `card.md` file.

If `items.jsonl` is missing or cannot be read, the check stops with
a path-specific error. Invalid JSON lines also stop parsing and
report the line number.

A missing `card.md` is reported as an issue. If the file exists
but cannot be read as UTF-8, the check stops with a path-specific
error.

A bank is reported as `VALID` when all checks pass. Otherwise,
the checker prints the issues it found and exits unsuccessfully.

All top-level fields are required during JSON parsing, except
`content.audio` and `content.is_word`, which are optional.

The `source` and `licence` fields must be present as strings.
The validator additionally rejects an empty or whitespace-only
`licence`, but does not check whether `source` is empty or accurate.

The checker does not verify whether the stated licence actually
grants the required rights.

## Calibration

Once a bank has answers from enough learners (a few hundred per item for a
2PL; fewer for Rasch), each item's difficulty and discrimination are
estimated from them (marginal maximum likelihood), the starting estimates
replaced, and items that fit badly (that strong learners miss, or that
discriminate nothing) flagged for review. Calibration runs offline, like
fitting a line model, and its result is a new version of the bank.

## Mapping to CEFR

θ is a number; a level is a decision. The cut-off between, say, B1 and B2 is
set by **standard setting**: learners whose level is known by other means
(a certificate, a teacher's assessment) take the test, and the cut-offs are
placed where they best separate them (the Council of Europe's manual for
relating examinations to the CEFR, 2009, describes the methods). Until such
data exists, the cut-offs sit where the items' starting difficulties put
them, and the levels are **provisional** — said so wherever they are shown.

## Keeping the level up to date

Practice is a stream of answers to items of known difficulty: a line written
down, a line shadowed, a vote on a line. Each updates θ by the same model:
a small step toward what the answer says (an online EAP update, or an
Elo-style step for speed), the step shrinking as answers accumulate. A
placement only starts this; practice does most of the work.

## Validation

- **Simulation** (no learners needed): invented learners at known θ answer
  by the model; report how often the test lands within one level and within
  half a level, per level, and how many items it takes. This sets the
  stopping rule and the bank's size, and catches mistakes in the engine.
  Simulated results are labelled as such, never reported as accuracy.
- **Real learners**: a benchmark of learners with an outside level who take
  the test (and, for some, take it again a week later): agreement within one
  level per level, and test–retest consistency.

## Interface

```rust
pub enum Task {
    Vocabulary,
    Dictation,
    Shadowing,
}

pub struct ItemContent {
    pub text: String,
    pub audio: Option<String>,
    pub is_word: Option<bool>,
}

pub struct Item {
    pub id: String,
    pub skill: Option<Skill>,
    pub task: Task,
    pub content: ItemContent,
    pub difficulty: f64,
    pub discrimination: f64,
    pub words: u32,
    pub calibrated: bool,
    pub source: String,
    pub licence: String,
}

pub struct Answer {
    pub item: String,
    pub right: u32,
    pub of: u32,
}

pub struct Estimate {
    pub theta: f64,
    pub se: f64,
}

pub fn estimate(
    answers: &[Answer],
    bank: &Bank,
    prior: Prior,
) -> Result<Estimate, PlacementError>;

pub fn next_item<'a>(
    bank: &'a Bank,
    now: Estimate,
    taken: &[String],
    part: Task,
    seed: u64,
) -> Option<&'a Item>;

pub fn finished(now: Estimate, asked: usize, rule: StopRule) -> bool;

pub fn level(theta: f64, cuts: Cuts) -> Level;

pub fn update(
    now: Estimate,
    item: &Item,
    answer: &Answer,
) -> Result<Estimate, PlacementError>;
```

`Estimate`, `StopRule` and `Cuts` are `Copy`, so they are passed by value.
`estimate` refuses a prior whose mean isn't finite or whose SD isn't positive
and finite, and an answer for an item the bank doesn't have; an answer with
more words right than asked counts as all right. `next_item` takes one `seed`
for a whole test: the number of items already taken is mixed into it, so each
item is a fresh draw and the same seed still gives the same test. `update` is
`estimate` with the current estimate as the prior and one answer, so it agrees
with estimating from all the answers at once. Its standard error never falls
below 0.15, so a learner who has practised for months can still move. It takes
answers to lines written down or shadowed; a vote on a line (too easy, just
right, too hard) can't be fed in yet, and is left for later in
[#22](https://github.com/Cueiq/sanjeh/issues/22).

An app keeps a learner's level up to date by feeding `update` one practice
answer at a time, starting from the placement estimate:

```rust
// `level` starts as the estimate from the placement test, an `Estimate`.
let mut level = placed;
for (line, answer) in practice_results {   // an `&Item` and its `Answer`
    level = update(level, line, &answer)?;
}
// level.theta is on the same scale as `line`'s levels, so the app can pick
// the next lines near it.
```

Scoring an answer (which words were right) is the caller's: it depends on
how the answer was given (typed, spoken) and is not part of placement.

## Privacy

Placement needs only answers: item ids and how many words were right. No
audio, no typed text, nothing about the learner, is part of its input or of
any benchmark built from it without their consent.

## Open questions

- How many made-up words, and how they are scored, for learners whose first
  language is close to English (they recognise cognates) or far from it.
- Whether listening items should allow one replay, as practice does.
- How much a learner's own stated level should weigh in the prior.

## References

- Bock, R. D. and Mislevy, R. J. (1982). Adaptive EAP estimation of ability
  in a microcomputer environment. *Applied Psychological Measurement* 6(4).
- Council of Europe (2009). *Relating Language Examinations to the Common
  European Framework of Reference for Languages: A Manual.*
- Huibregtse, I., Admiraal, W. and Meara, P. (2002). Scores on a yes–no
  vocabulary test: correction for guessing and response style. *Language
  Testing* 19(3).
- Keuleers, E. and Brysbaert, M. (2010). Wuggy: A multilingual pseudoword
  generator. *Behavior Research Methods* 42(3).
- Kingsbury, G. G. and Zara, A. R. (1989). Procedures for selecting items
  for computerized adaptive tests. *Applied Measurement in Education* 2(4).
- Lemhöfer, K. and Broersma, M. (2012). Introducing LexTALE: A quick and
  valid Lexical Test for Advanced Learners of English. *Behavior Research
  Methods* 44(2).
- Nation, I. S. P. (1990). *Teaching and Learning Vocabulary*; Schmitt, N.,
  Schmitt, D. and Clapham, C. (2001). Developing and exploring the behaviour
  of two new versions of the Vocabulary Levels Test. *Language Testing* 18(1).
- van der Linden, W. J. and Glas, C. A. W., eds. (2010). *Elements of
  Adaptive Testing.* Springer.

## The work

Tracked in [#10](https://github.com/Cueiq/sanjeh/issues/10); each step
is its own issue. The first three need no data; calibration, mapping and the
real benchmark need learners, so they wait on the public benchmark and the
rating tools ([#1](https://github.com/Cueiq/sanjeh/issues/1),
[#2](https://github.com/Cueiq/sanjeh/issues/2)).

| # | Step | Section |
|---|---|---|
| [#11](https://github.com/Cueiq/sanjeh/issues/11) | Review the design and settle its open questions | [Open questions](#open-questions) |
| [#12](https://github.com/Cueiq/sanjeh/issues/12) | The adaptive test engine: estimate, choose the next item, stop | [Estimating](#estimating-the-level), [Choosing](#choosing-the-next-item), [Stopping](#stopping) |
| [#13](https://github.com/Cueiq/sanjeh/issues/13) | Simulated learners, to test the engine before any data | [Validation](#validation) |
| [#14](https://github.com/Cueiq/sanjeh/issues/14) | The item bank format | [The item bank](#the-item-bank) |
| [#15](https://github.com/Cueiq/sanjeh/issues/15) | Vocabulary yes/no items, scored with a correction for guessing | [Vocabulary yes/no](#vocabulary-yesno) |
| [#16](https://github.com/Cueiq/sanjeh/issues/16) | A made-up word generator | [Vocabulary yes/no](#vocabulary-yesno) |
| [#17](https://github.com/Cueiq/sanjeh/issues/17) | Listening items from openly licensed audio | [Listening items](#listening-items) |
| [#18](https://github.com/Cueiq/sanjeh/issues/18) | Speaking items | [Speaking items](#speaking-items) |
| [#19](https://github.com/Cueiq/sanjeh/issues/19) | Calibrating items from learners' answers | [Calibration](#calibration) |
| [#20](https://github.com/Cueiq/sanjeh/issues/20) | Mapping ability to CEFR levels | [Mapping to CEFR](#mapping-to-cefr) |
| [#21](https://github.com/Cueiq/sanjeh/issues/21) | A real benchmark of learners with a known level | [Validation](#validation) |
| [#22](https://github.com/Cueiq/sanjeh/issues/22) | Keeping the level up to date from practice | [Keeping the level up to date](#keeping-the-level-up-to-date) |
| [#23](https://github.com/Cueiq/sanjeh/issues/23) | `sanjeh placement simulate` and `try` | [Interface](#interface) |
