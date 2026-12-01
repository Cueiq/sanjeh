//! Item bank data types and JSONL parsing.

use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    io::BufRead,
};

use crate::levels::Level;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Skill {
    Ear,
    Mouth,
    Vocabulary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Task {
    YesNo,
    Dictation,
    Say,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemContent {
    pub text: String,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_word: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub skill: Skill,
    pub task: Task,
    pub content: ItemContent,
    pub words: u32,
    pub difficulty: f64,
    pub discrimination: f64,
    pub calibrated: bool,
    pub source: String,
    pub licence: String,
}

/// Errors that can occur while parsing an item bank.
#[derive(Debug)]
pub enum ItemBankParseError {
    Io(std::io::Error),

    InvalidJson { line: usize, source: serde_json::Error },
}

impl std::fmt::Display for ItemBankParseError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(source) => {
                write!(formatter, "failed to read item bank: {source}")
            }

            Self::InvalidJson { line, source } => {
                write!(formatter, "invalid JSON at line {line}: {source}")
            }
        }
    }
}

impl std::error::Error for ItemBankParseError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(source) => Some(source),

            Self::InvalidJson { source, .. } => Some(source),
        }
    }
}

/// A problem found while checking an item bank.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemBankValidationIssue {
    MissingLicence { item_id: String },

    DuplicateId { item_id: String },

    EmptyContent { item_id: String },

    MissingWordLabel { item_id: String },

    MissingAudioReference { item_id: String },

    InvalidDifficulty { item_id: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemBankReport {
    pub total_items: usize,
    pub skill_counts: HashMap<Skill, usize>,
    pub difficulty_counts: HashMap<Level, usize>,
    pub issues: Vec<ItemBankValidationIssue>,
}

/// Parses a JSONL item bank into a vector of items.
/// Each line must contain one valid JSON item.
pub fn parse_items_jsonl<R: BufRead>(reader: R) -> Result<Vec<Item>, ItemBankParseError> {
    let mut items = Vec::new();

    for (line_number, line_result) in reader.lines().enumerate() {
        let line_number = line_number + 1;

        let line = line_result.map_err(ItemBankParseError::Io)?;

        let item: Item = serde_json::from_str(&line).map_err(|source| ItemBankParseError::InvalidJson {
            line: line_number,
            source,
        })?;

        items.push(item);
    }

    Ok(items)
}

/// Validates items and collects statistics about the item bank.
pub fn validate_items(items: &[Item]) -> ItemBankReport {
    let mut report = ItemBankReport {
        total_items: items.len(),

        skill_counts: HashMap::from([(Skill::Ear, 0), (Skill::Mouth, 0), (Skill::Vocabulary, 0)]),

        difficulty_counts: Level::ALL.into_iter().map(|level| (level, 0)).collect(),

        issues: Vec::new(),
    };

    let mut seen_ids = HashSet::new();
    let mut reported_duplicate_ids = HashSet::new();

    for item in items {
        // Count items by skill.
        *report.skill_counts.entry(item.skill).or_insert(0) += 1;

        // Check for duplicate IDs.
        if !seen_ids.insert(item.id.as_str()) && reported_duplicate_ids.insert(item.id.as_str()) {
            report.issues.push(ItemBankValidationIssue::DuplicateId {
                item_id: item.id.clone(),
            });
        }

        // Check that the licence is not empty.
        if item.licence.trim().is_empty() {
            report.issues.push(ItemBankValidationIssue::MissingLicence {
                item_id: item.id.clone(),
            });
        }

        // Check that the item's text is not empty.
        if item.content.text.trim().is_empty() {
            report.issues.push(ItemBankValidationIssue::EmptyContent {
                item_id: item.id.clone(),
            });
        }

        // A yes/no item must specify whether its text is a real word.
        if item.task == Task::YesNo && item.content.is_word.is_none() {
            report.issues.push(ItemBankValidationIssue::MissingWordLabel {
                item_id: item.id.clone(),
            });
        }

        // A dictation item must reference an audio file.
        let has_audio_reference = item
            .content
            .audio
            .as_deref()
            .is_some_and(|path| !path.trim().is_empty());

        if item.task == Task::Dictation && !has_audio_reference {
            report.issues.push(ItemBankValidationIssue::MissingAudioReference {
                item_id: item.id.clone(),
            });
        }

        // Difficulty must be a finite value between 1 and 6.
        if !item.difficulty.is_finite() || !(1.0..=6.0).contains(&item.difficulty) {
            report.issues.push(ItemBankValidationIssue::InvalidDifficulty {
                item_id: item.id.clone(),
            });
        } else {
            let level = Level::of_rank(item.difficulty);

            *report.difficulty_counts.entry(level).or_insert(0) += 1;
        }
    }

    report
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_item_json(id: &str) -> String {
        format!(
            r#"{{"id":"{id}","skill":"ear","task":"dictation","content":{{"text":"Can I get a coffee, please?","audio":"cv/0412.mp3"}},"words":6,"difficulty":3.4,"discrimination":1.0,"calibrated":false,"source":"Common Voice","licence":"CC0"}}"#
        )
    }

    fn make_test_item(id: &str, skill: Skill, task: Task, difficulty: f64) -> Item {
        let content = match task {
            Task::YesNo => ItemContent {
                text: "Is this a real word?".to_string(),
                audio: None,
                is_word: Some(false),
            },

            Task::Dictation => ItemContent {
                text: "Can I get a coffee?".to_string(),
                audio: Some("audio/test.mp3".to_string()),
                is_word: None,
            },

            Task::Say => ItemContent {
                text: "Hello there!".to_string(),
                audio: None,
                is_word: None,
            },
        };

        Item {
            id: id.to_string(),
            skill,
            task,
            content,
            words: 3,
            difficulty,
            discrimination: 1.0,
            calibrated: false,
            source: "Test".to_string(),
            licence: "CC0".to_string(),
        }
    }

    #[test]
    fn skill_serializes_to_lowercase() {
        assert_eq!(serde_json::to_string(&Skill::Ear).unwrap(), "\"ear\"");
        assert_eq!(serde_json::to_string(&Skill::Mouth).unwrap(), "\"mouth\"");
        assert_eq!(serde_json::to_string(&Skill::Vocabulary).unwrap(), "\"vocabulary\"");
    }

    #[test]
    fn skill_deserializes_from_lowercase() {
        assert_eq!(serde_json::from_str::<Skill>("\"ear\"").unwrap(), Skill::Ear);
        assert_eq!(serde_json::from_str::<Skill>("\"mouth\"").unwrap(), Skill::Mouth);
        assert_eq!(
            serde_json::from_str::<Skill>("\"vocabulary\"").unwrap(),
            Skill::Vocabulary
        );
    }

    #[test]
    fn task_serializes_to_kebab_case() {
        assert_eq!(serde_json::to_string(&Task::YesNo).unwrap(), "\"yes-no\"");
        assert_eq!(serde_json::to_string(&Task::Dictation).unwrap(), "\"dictation\"");
        assert_eq!(serde_json::to_string(&Task::Say).unwrap(), "\"say\"");
    }

    #[test]
    fn task_deserializes_from_kebab_case() {
        assert_eq!(serde_json::from_str::<Task>("\"yes-no\"").unwrap(), Task::YesNo);
        assert_eq!(serde_json::from_str::<Task>("\"dictation\"").unwrap(), Task::Dictation);
        assert_eq!(serde_json::from_str::<Task>("\"say\"").unwrap(), Task::Say);
    }

    #[test]
    fn item_content_deserializes_without_optional_fields() {
        let json = r#"{"text":"How are you today?"}"#;

        let content: ItemContent = serde_json::from_str(json).unwrap();

        assert_eq!(content.text, "How are you today?");
        assert_eq!(content.audio, None);
        assert_eq!(content.is_word, None);
    }

    #[test]
    fn item_content_preserves_false_is_word_value() {
        let json = r#"{"text":"blorf","is_word":false}"#;

        let content: ItemContent = serde_json::from_str(json).unwrap();

        assert_eq!(content.is_word, Some(false));
    }

    #[test]
    fn item_content_skips_missing_optional_fields_when_serializing() {
        let content = ItemContent {
            text: "How are you?".to_string(),
            audio: None,
            is_word: None,
        };

        let serialized = serde_json::to_value(&content).unwrap();

        let expected = serde_json::json!({
            "text": "How are you?"
        });

        assert_eq!(serialized, expected);
    }

    #[test]
    fn item_matches_documented_bank_format() {
        let json = r#"
        {
            "id": "listen-cv-0412",
            "skill": "ear",
            "task": "dictation",
            "content": {
                "text": "Can I get a coffee, please?",
                "audio": "cv/0412.mp3"
            },
            "words": 6,
            "difficulty": 3.4,
            "discrimination": 1.0,
            "calibrated": false,
            "source": "Common Voice",
            "licence": "CC0"
        }
        "#;

        let item: Item = serde_json::from_str(json).unwrap();

        assert_eq!(item.skill, Skill::Ear);
        assert_eq!(item.task, Task::Dictation);
        assert_eq!(item.words, 6);
        assert_eq!(item.content.audio.as_deref(), Some("cv/0412.mp3"));

        let serialized = serde_json::to_value(&item).unwrap();
        let expected: serde_json::Value = serde_json::from_str(json).unwrap();

        assert_eq!(serialized, expected);
    }

    #[test]
    fn parse_items_jsonl_parses_multiple_items() {
        let json = format!("{}\n{}", valid_item_json("item-1"), valid_item_json("item-2"));

        let reader = std::io::Cursor::new(json);

        let items = parse_items_jsonl(reader).unwrap();

        assert_eq!(items.len(), 2);
        assert_eq!(items[0].id, "item-1");
        assert_eq!(items[1].id, "item-2");
    }

    #[test]
    fn parse_items_jsonl_reports_invalid_json_line() {
        let json = format!("{}\n{{ invalid json }}", valid_item_json("item-1"));

        let reader = std::io::Cursor::new(json);

        let error = parse_items_jsonl(reader).unwrap_err();

        assert!(matches!(&error, ItemBankParseError::InvalidJson { line: 2, .. }));

        assert!(error.to_string().contains("line 2"));

        assert!(std::error::Error::source(&error).is_some());
    }

    #[test]
    fn parse_items_jsonl_returns_empty_vector_for_empty_input() {
        let reader = std::io::Cursor::new("");

        let items = parse_items_jsonl(reader).unwrap();

        assert!(items.is_empty());
    }

    #[test]
    fn validate_items_counts_skills_and_difficulty_levels() {
        let items = vec![
            make_test_item("ear-a1", Skill::Ear, Task::Say, 1.5),
            make_test_item("ear-b1", Skill::Ear, Task::Dictation, 3.5),
            make_test_item("mouth-a2", Skill::Mouth, Task::YesNo, 2.5),
            make_test_item("vocab-c1", Skill::Vocabulary, Task::Say, 5.5),
        ];

        let report = validate_items(&items);

        assert_eq!(report.total_items, 4);

        assert_eq!(report.skill_counts[&Skill::Ear], 2);
        assert_eq!(report.skill_counts[&Skill::Mouth], 1);
        assert_eq!(report.skill_counts[&Skill::Vocabulary], 1);

        assert_eq!(report.difficulty_counts[&Level::A1], 1);
        assert_eq!(report.difficulty_counts[&Level::A2], 1);
        assert_eq!(report.difficulty_counts[&Level::B1], 1);
        assert_eq!(report.difficulty_counts[&Level::C1], 1);

        assert!(report.issues.is_empty());
    }

    #[test]
    fn validate_items_reports_duplicate_ids_only_once() {
        let items = vec![
            make_test_item("item-1", Skill::Ear, Task::Say, 2.5),
            make_test_item("item-1", Skill::Mouth, Task::Say, 3.5),
            make_test_item("item-1", Skill::Vocabulary, Task::Say, 4.5),
        ];

        let report = validate_items(&items);

        let duplicate_count = report
            .issues
            .iter()
            .filter(|issue| {
                matches!(
                    issue,
                    ItemBankValidationIssue::DuplicateId { item_id }
                        if item_id == "item-1"
                )
            })
            .count();

        assert_eq!(duplicate_count, 1);
    }

    #[test]
    fn validate_items_reports_missing_required_fields() {
        let mut missing_licence = make_test_item("item-1", Skill::Ear, Task::Say, 2.5);
        missing_licence.licence = "  ".to_string();

        let mut empty_content = make_test_item("item-2", Skill::Mouth, Task::Say, 3.5);
        empty_content.content.text = "   ".to_string();

        let mut missing_word_label = make_test_item("item-3", Skill::Vocabulary, Task::YesNo, 2.5);
        missing_word_label.content.is_word = None;

        let mut missing_audio = make_test_item("item-4", Skill::Ear, Task::Dictation, 3.5);
        missing_audio.content.audio = None;

        let items = vec![missing_licence, empty_content, missing_word_label, missing_audio];

        let report = validate_items(&items);

        assert!(report.issues.contains(&ItemBankValidationIssue::MissingLicence {
            item_id: "item-1".to_string(),
        }));

        assert!(report.issues.contains(&ItemBankValidationIssue::EmptyContent {
            item_id: "item-2".to_string(),
        }));

        assert!(report.issues.contains(&ItemBankValidationIssue::MissingWordLabel {
            item_id: "item-3".to_string(),
        }));

        assert!(report.issues.contains(&ItemBankValidationIssue::MissingAudioReference {
            item_id: "item-4".to_string(),
        }));

        assert_eq!(report.issues.len(), 4);
    }

    #[test]
    fn validate_items_reports_invalid_difficulty() {
        let items = vec![
            make_test_item("item-nan", Skill::Ear, Task::Say, f64::NAN),
            make_test_item("item-high", Skill::Mouth, Task::Say, 6.5),
            make_test_item("item-low", Skill::Vocabulary, Task::Say, 0.5),
        ];

        let report = validate_items(&items);

        assert_eq!(
            report
                .issues
                .iter()
                .filter(|issue| { matches!(issue, ItemBankValidationIssue::InvalidDifficulty { .. }) })
                .count(),
            3
        );

        let valid_difficulty_count: usize = report.difficulty_counts.values().sum();

        assert_eq!(valid_difficulty_count, 0);
    }

    #[test]
    fn validate_items_handles_empty_bank() {
        let report = validate_items(&[]);

        assert_eq!(report.total_items, 0);
        assert!(report.issues.is_empty());

        assert!(report.skill_counts.values().all(|count| *count == 0));
        assert!(report.difficulty_counts.values().all(|count| *count == 0));
    }
}
