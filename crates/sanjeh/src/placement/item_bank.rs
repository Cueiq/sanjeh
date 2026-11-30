//! Item bank data types and JSONL parsing.

use serde::{Deserialize, Serialize};
use std::io::BufRead;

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

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_item_json(id: &str) -> String {
        format!(
            r#"{{"id":"{id}","skill":"ear","task":"dictation","content":{{"text":"Can I get a coffee, please?","audio":"cv/0412.mp3"}},"words":6,"difficulty":3.4,"discrimination":1.0,"calibrated":false,"source":"Common Voice","licence":"CC0"}}"#
        )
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
}
