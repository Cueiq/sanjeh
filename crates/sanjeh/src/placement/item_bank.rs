//! Item bank data types and JSONL parsing.

use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{self, BufRead, BufReader, Read},
    path::{Component, Path, PathBuf},
};

use super::{Item, Skill, Task};
use crate::levels::Level;

/// An error found while parsing an item bank.
#[derive(Debug)]
pub enum ItemBankParseError {
    /// An I/O error occurred while reading the JSONL file.
    Io(std::io::Error),

    /// A JSON object could not be parsed at the given line.
    InvalidJson {
        /// The one-based line number.
        line: usize,

        /// The underlying JSON parsing error.
        source: serde_json::Error,
    },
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

/// The result of checking a placement item bank directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemBankCheckReport {
    /// Item statistics and validation issues.
    pub item_report: ItemBankReport,

    /// Whether the bank contains a readable `card.md` file.
    pub card_exists: bool,
}

impl ItemBankCheckReport {
    /// Whether the bank passed all checks.
    pub fn is_valid(&self) -> bool {
        self.card_exists && self.item_report.issues.is_empty()
    }
}

/// Errors that prevent a placement item bank from being checked.
#[derive(Debug)]
pub enum ItemBankCheckError {
    /// An I/O error occurred while accessing a bank file.
    Io {
        /// The path of the file that could not be accessed.
        path: PathBuf,

        /// The underlying I/O error.
        source: io::Error,
    },

    /// An error occurred while parsing the bank's JSONL file.
    Parse(
        /// The underlying parsing error.
        ItemBankParseError,
    ),
}

impl std::fmt::Display for ItemBankCheckError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io { path, source } => {
                write!(formatter, "{}: {source}", path.display())
            }

            Self::Parse(source) => {
                write!(formatter, "{source}")
            }
        }
    }
}

impl std::error::Error for ItemBankCheckError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::Parse(source) => Some(source),
        }
    }
}

/// A validation problem found in a placement item bank.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemBankValidationIssue {
    /// An item's licence is missing or contains only whitespace.
    MissingLicence {
        /// The identifier of the affected item.
        item_id: String,
    },

    /// An item identifier is duplicated within the bank.
    DuplicateId {
        /// The duplicated item identifier.
        item_id: String,
    },

    /// An item's text is empty or contains only whitespace.
    EmptyContent {
        /// The identifier of the affected item.
        item_id: String,
    },

    /// A vocabulary item does not specify whether its text is a real word.
    MissingWordLabel {
        /// The identifier of the affected item.
        item_id: String,
    },

    /// A dictation item does not reference an audio file.
    MissingAudioReference {
        /// The identifier of the affected item.
        item_id: String,
    },

    /// An item's difficulty is invalid.
    InvalidDifficulty {
        /// The identifier of the affected item.
        item_id: String,
    },

    /// An item's discrimination parameter is not finite and positive.
    InvalidDiscrimination {
        /// The identifier of the affected item.
        item_id: String,
    },

    /// A referenced audio file does not exist or is empty.
    MissingAudio {
        /// The identifier of the affected item.
        item_id: String,

        /// The audio path relative to the bank directory.
        path: String,
    },

    /// An item's skill does not match its task.
    SkillTaskMismatch {
        /// The identifier of the affected item.
        item_id: String,
    },

    /// An item has no words to score.
    ZeroWords {
        /// The identifier of the affected item.
        item_id: String,
    },

    /// An audio reference uses an absolute path or a parent-directory component.
    InvalidAudioPath {
        /// The identifier of the affected item.
        item_id: String,

        /// The invalid audio path.
        path: String,
    },

    /// A referenced audio path cannot be read as a regular file.
    UnreadableAudio {
        /// The identifier of the affected item.
        item_id: String,

        /// The audio path relative to the bank directory.
        path: String,
    },
}

/// Statistics and validation issues collected from a placement item bank.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemBankReport {
    /// Total number of parsed items.
    pub total_items: usize,

    /// Number of items for each skill.
    pub skill_counts: HashMap<Skill, usize>,

    /// Number of items for each task.
    pub task_counts: HashMap<Task, usize>,

    /// Number of valid difficulties assigned to each CEFR level.
    pub difficulty_counts: HashMap<Level, usize>,

    /// Validation issues found in the items.
    pub issues: Vec<ItemBankValidationIssue>,
}

/// Parses a JSONL item bank into a vector of items.
/// Each line must contain one valid JSON item.
pub fn parse_items_jsonl<R: BufRead>(reader: R) -> Result<Vec<Item>, ItemBankParseError> {
    let mut items = Vec::new();

    for (line_number, line_result) in reader.lines().enumerate() {
        let line_number = line_number + 1;

        let line = line_result.map_err(ItemBankParseError::Io)?;

        if line.trim().is_empty() {
            continue;
        }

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

        skill_counts: HashMap::from([(Skill::Ear, 0), (Skill::Mouth, 0)]),

        task_counts: HashMap::from([(Task::Vocabulary, 0), (Task::Dictation, 0), (Task::Shadowing, 0)]),

        difficulty_counts: Level::ALL.into_iter().map(|level| (level, 0)).collect(),

        issues: Vec::new(),
    };

    let mut seen_ids = HashSet::new();
    let mut reported_duplicate_ids = HashSet::new();

    for item in items {
        // Count items by skill when the task measures an individual skill.
        if let Some(skill) = item.skill {
            *report.skill_counts.entry(skill).or_insert(0) += 1;
        }

        // Count items by task.
        *report.task_counts.entry(item.task).or_insert(0) += 1;

        let skill_matches_task = matches!(
            (item.skill, item.task),
            (None, Task::Vocabulary) | (Some(Skill::Ear), Task::Dictation) | (Some(Skill::Mouth), Task::Shadowing)
        );

        if !skill_matches_task {
            report.issues.push(ItemBankValidationIssue::SkillTaskMismatch {
                item_id: item.id.clone(),
            });
        }

        if item.words == 0 {
            report.issues.push(ItemBankValidationIssue::ZeroWords {
                item_id: item.id.clone(),
            });
        }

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

        // A vocabulary item must specify whether its text is a real word.
        if item.task == Task::Vocabulary && item.content.is_word.is_none() {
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

        let difficulty_is_valid =
            item.difficulty.is_finite() && (item.calibrated || (1.0..=6.0).contains(&item.difficulty));

        if !difficulty_is_valid {
            report.issues.push(ItemBankValidationIssue::InvalidDifficulty {
                item_id: item.id.clone(),
            });
        } else {
            let level = Level::of_rank(item.difficulty);

            *report.difficulty_counts.entry(level).or_insert(0) += 1;
        }

        // Discrimination must be finite and positive.
        if !item.discrimination.is_finite() || item.discrimination <= 0.0 {
            report.issues.push(ItemBankValidationIssue::InvalidDiscrimination {
                item_id: item.id.clone(),
            });
        }
    }

    report
}

/// Checks a placement item bank directory.
///
/// The directory must contain an `items.jsonl` file.
/// A readable `card.md` is also required.
pub fn check_item_bank(directory: impl AsRef<Path>) -> Result<ItemBankCheckReport, ItemBankCheckError> {
    let directory = directory.as_ref();

    // Check whether card.md exists and can be read as UTF-8.
    let card_path = directory.join("card.md");

    let card_exists = match fs::read_to_string(&card_path) {
        Ok(_) => true,

        Err(source) if source.kind() == io::ErrorKind::NotFound => false,

        Err(source) => {
            return Err(ItemBankCheckError::Io {
                path: card_path,
                source,
            });
        }
    };

    // Open and parse items.jsonl.
    let items_path = directory.join("items.jsonl");

    let items_file = File::open(&items_path).map_err(|source| ItemBankCheckError::Io {
        path: items_path.clone(),
        source,
    })?;

    let items = parse_items_jsonl(BufReader::new(items_file)).map_err(|error| match error {
        ItemBankParseError::Io(source) => ItemBankCheckError::Io {
            path: items_path.clone(),
            source,
        },
        parse_error => ItemBankCheckError::Parse(parse_error),
    })?;

    // Run the existing item-level validation.
    let mut item_report = validate_items(&items);

    // Check every audio file that an item references.
    for item in &items {
        let Some(audio_reference) = item.content.audio.as_deref().filter(|path| !path.trim().is_empty()) else {
            continue;
        };

        let audio_reference_path = Path::new(audio_reference);

        let has_invalid_component = audio_reference_path.components().any(|component| {
            matches!(
                component,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        });

        if audio_reference_path.is_absolute() || has_invalid_component {
            item_report.issues.push(ItemBankValidationIssue::InvalidAudioPath {
                item_id: item.id.clone(),
                path: audio_reference.to_string(),
            });

            continue;
        }

        let audio_path = directory.join(audio_reference_path);

        let audio_issue = match fs::metadata(&audio_path) {
            Err(source) if source.kind() == io::ErrorKind::NotFound => Some(ItemBankValidationIssue::MissingAudio {
                item_id: item.id.clone(),
                path: audio_reference.to_string(),
            }),

            Err(_) => Some(ItemBankValidationIssue::UnreadableAudio {
                item_id: item.id.clone(),
                path: audio_reference.to_string(),
            }),

            Ok(metadata) if !metadata.is_file() => Some(ItemBankValidationIssue::UnreadableAudio {
                item_id: item.id.clone(),
                path: audio_reference.to_string(),
            }),

            Ok(_) => {
                let audio_is_readable = match File::open(&audio_path) {
                    Ok(mut file) => {
                        let mut first_byte = [0_u8; 1];

                        file.read(&mut first_byte)
                    }

                    Err(source) => Err(source),
                };

                match audio_is_readable {
                    Ok(0) => Some(ItemBankValidationIssue::MissingAudio {
                        item_id: item.id.clone(),
                        path: audio_reference.to_string(),
                    }),

                    Ok(_) => None,

                    Err(_) => Some(ItemBankValidationIssue::UnreadableAudio {
                        item_id: item.id.clone(),
                        path: audio_reference.to_string(),
                    }),
                }
            }
        };

        if let Some(issue) = audio_issue {
            item_report.issues.push(issue);
        }
    }

    Ok(ItemBankCheckReport {
        item_report,
        card_exists,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::placement::ItemContent;

    fn valid_item_json(id: &str) -> String {
        format!(
            r#"{{"id":"{id}","skill":"ear","task":"dictation","content":{{"text":"Can I get a coffee, please?","audio":"cv/0412.mp3"}},"words":6,"difficulty":3.4,"discrimination":1.0,"calibrated":false,"source":"Common Voice","licence":"CC0"}}"#
        )
    }

    fn make_test_item(id: &str, skill: Option<Skill>, task: Task, difficulty: f64) -> Item {
        let content = match task {
            Task::Vocabulary => ItemContent {
                text: "Is this a real word?".to_string(),
                audio: None,
                is_word: Some(false),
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

    fn temporary_bank_directory() -> std::path::PathBuf {
        use std::sync::atomic::{AtomicUsize, Ordering};

        static NEXT_ID: AtomicUsize = AtomicUsize::new(0);

        let directory = std::env::temp_dir().join(format!(
            "sanjeh-placement-bank-{}-{}",
            std::process::id(),
            NEXT_ID.fetch_add(1, Ordering::Relaxed),
        ));

        std::fs::create_dir_all(&directory).unwrap();

        directory
    }

    #[test]
    fn check_item_bank_accepts_readable_bank() {
        let directory = temporary_bank_directory();

        std::fs::create_dir_all(directory.join("cv")).unwrap();

        std::fs::write(directory.join("card.md"), "# Test placement bank\n").unwrap();

        std::fs::write(directory.join("items.jsonl"), valid_item_json("item-1")).unwrap();

        std::fs::write(directory.join("cv/0412.mp3"), b"test audio data").unwrap();

        let report = check_item_bank(&directory).unwrap();

        assert!(report.card_exists);
        assert!(report.is_valid());
        assert_eq!(report.item_report.total_items, 1);
        assert!(report.item_report.issues.is_empty());

        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn check_item_bank_reports_missing_card_and_audio() {
        let directory = temporary_bank_directory();

        std::fs::write(directory.join("items.jsonl"), valid_item_json("item-1")).unwrap();

        let report = check_item_bank(&directory).unwrap();

        assert!(!report.card_exists);
        assert!(!report.is_valid());

        assert!(
            report
                .item_report
                .issues
                .contains(&ItemBankValidationIssue::MissingAudio {
                    item_id: "item-1".to_string(),
                    path: "cv/0412.mp3".to_string(),
                })
        );

        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn check_item_bank_reports_missing_items_file() {
        let directory = temporary_bank_directory();

        let result = check_item_bank(&directory);

        assert!(matches!(result, Err(ItemBankCheckError::Io { .. })));

        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn check_item_bank_reports_items_read_error_with_path() {
        let directory = temporary_bank_directory();
        let items_path = directory.join("items.jsonl");

        std::fs::write(&items_path, [0xFF]).unwrap();

        let result = check_item_bank(&directory);

        assert!(matches!(
            result,
            Err(ItemBankCheckError::Io { path, source })
                if path == items_path && source.kind() == io::ErrorKind::InvalidData
        ));

        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn check_item_bank_rejects_parent_audio_paths() {
        let directory = temporary_bank_directory();

        std::fs::write(directory.join("card.md"), "# Test bank\n").unwrap();

        let json = valid_item_json("item-1").replace("cv/0412.mp3", "../outside.mp3");

        std::fs::write(directory.join("items.jsonl"), json).unwrap();

        let report = check_item_bank(&directory).unwrap();

        assert!(
            report
                .item_report
                .issues
                .contains(&ItemBankValidationIssue::InvalidAudioPath {
                    item_id: "item-1".to_string(),
                    path: "../outside.mp3".to_string(),
                })
        );

        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn check_item_bank_rejects_absolute_audio_paths() {
        let directory = temporary_bank_directory();

        std::fs::write(directory.join("card.md"), "# Test bank\n").unwrap();

        let absolute_audio_path = std::env::temp_dir().join("outside.mp3");

        let mut item: serde_json::Value = serde_json::from_str(&valid_item_json("item-1")).unwrap();

        item["content"]["audio"] = serde_json::Value::String(absolute_audio_path.to_string_lossy().into_owned());

        let json = serde_json::to_string(&item).unwrap();

        std::fs::write(directory.join("items.jsonl"), json).unwrap();

        let report = check_item_bank(&directory).unwrap();

        assert!(
            report
                .item_report
                .issues
                .contains(&ItemBankValidationIssue::InvalidAudioPath {
                    item_id: "item-1".to_string(),
                    path: absolute_audio_path.to_string_lossy().into_owned(),
                })
        );

        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn check_item_bank_continues_after_unreadable_audio() {
        let directory = temporary_bank_directory();

        std::fs::write(directory.join("card.md"), "# Test bank\n").unwrap();

        std::fs::create_dir_all(directory.join("cv/0412.mp3")).unwrap();

        let unreadable_item = valid_item_json("item-1");
        let missing_audio_item = valid_item_json("item-2").replace("cv/0412.mp3", "cv/missing.mp3");

        let items = format!("{unreadable_item}\n{missing_audio_item}");

        std::fs::write(directory.join("items.jsonl"), items).unwrap();

        let report = check_item_bank(&directory).unwrap();

        assert!(
            report
                .item_report
                .issues
                .contains(&ItemBankValidationIssue::UnreadableAudio {
                    item_id: "item-1".to_string(),
                    path: "cv/0412.mp3".to_string(),
                })
        );

        assert!(
            report
                .item_report
                .issues
                .contains(&ItemBankValidationIssue::MissingAudio {
                    item_id: "item-2".to_string(),
                    path: "cv/missing.mp3".to_string(),
                })
        );

        assert!(!report.is_valid());

        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn skill_serializes_to_lowercase() {
        assert_eq!(serde_json::to_string(&Skill::Ear).unwrap(), "\"ear\"");
        assert_eq!(serde_json::to_string(&Skill::Mouth).unwrap(), "\"mouth\"");
    }

    #[test]
    fn skill_deserializes_from_lowercase() {
        assert_eq!(serde_json::from_str::<Skill>("\"ear\"").unwrap(), Skill::Ear);
        assert_eq!(serde_json::from_str::<Skill>("\"mouth\"").unwrap(), Skill::Mouth);
    }

    #[test]
    fn task_serializes_to_lowercase() {
        assert_eq!(serde_json::to_string(&Task::Vocabulary).unwrap(), "\"vocabulary\"");
        assert_eq!(serde_json::to_string(&Task::Dictation).unwrap(), "\"dictation\"");
        assert_eq!(serde_json::to_string(&Task::Shadowing).unwrap(), "\"shadowing\"");
    }

    #[test]
    fn task_deserializes_from_lowercase() {
        assert_eq!(
            serde_json::from_str::<Task>("\"vocabulary\"").unwrap(),
            Task::Vocabulary
        );
        assert_eq!(serde_json::from_str::<Task>("\"dictation\"").unwrap(), Task::Dictation);
        assert_eq!(serde_json::from_str::<Task>("\"shadowing\"").unwrap(), Task::Shadowing);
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

        assert_eq!(item.skill, Some(Skill::Ear));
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
            make_test_item("ear-a1", Some(Skill::Ear), Task::Dictation, 1.5),
            make_test_item("ear-b1", Some(Skill::Ear), Task::Dictation, 3.5),
            make_test_item("vocab-b1", None, Task::Vocabulary, 2.5),
            make_test_item("mouth-c1", Some(Skill::Mouth), Task::Shadowing, 5.5),
        ];

        let report = validate_items(&items);

        assert_eq!(report.total_items, 4);

        assert_eq!(report.skill_counts[&Skill::Ear], 2);
        assert_eq!(report.skill_counts[&Skill::Mouth], 1);

        assert_eq!(report.task_counts[&Task::Vocabulary], 1);
        assert_eq!(report.task_counts[&Task::Dictation], 2);
        assert_eq!(report.task_counts[&Task::Shadowing], 1);

        assert_eq!(report.difficulty_counts[&Level::A1], 1);
        assert_eq!(report.difficulty_counts[&Level::A2], 1);
        assert_eq!(report.difficulty_counts[&Level::B1], 1);
        assert_eq!(report.difficulty_counts[&Level::C1], 1);

        assert!(report.issues.is_empty());
    }

    #[test]
    fn validate_items_rejects_skill_task_mismatches() {
        let items = vec![
            make_test_item("ear-vocabulary", Some(Skill::Ear), Task::Vocabulary, 3.0),
            make_test_item("mouth-vocabulary", Some(Skill::Mouth), Task::Vocabulary, 3.0),
            make_test_item("ear-shadowing", Some(Skill::Ear), Task::Shadowing, 3.0),
            make_test_item("mouth-dictation", Some(Skill::Mouth), Task::Dictation, 3.0),
            make_test_item("no-skill-dictation", None, Task::Dictation, 3.0),
            make_test_item("no-skill-shadowing", None, Task::Shadowing, 3.0),
        ];

        let report = validate_items(&items);

        let mismatch_count = report
            .issues
            .iter()
            .filter(|issue| matches!(issue, ItemBankValidationIssue::SkillTaskMismatch { .. }))
            .count();

        assert_eq!(mismatch_count, 6);
    }

    #[test]
    fn validate_items_rejects_zero_words() {
        let mut item = make_test_item("zero-words", Some(Skill::Ear), Task::Dictation, 3.0);

        item.words = 0;

        let report = validate_items(&[item]);

        assert!(report.issues.contains(&ItemBankValidationIssue::ZeroWords {
            item_id: "zero-words".to_string(),
        }));
    }

    #[test]
    fn validate_items_reports_missing_required_fields() {
        let mut missing_licence = make_test_item("item-1", Some(Skill::Mouth), Task::Shadowing, 2.5);
        missing_licence.licence = "  ".to_string();

        let mut empty_content = make_test_item("item-2", Some(Skill::Mouth), Task::Shadowing, 3.5);
        empty_content.content.text = "   ".to_string();

        let mut missing_word_label = make_test_item("item-3", None, Task::Vocabulary, 2.5);
        missing_word_label.content.is_word = None;

        let mut missing_audio = make_test_item("item-4", Some(Skill::Ear), Task::Dictation, 3.5);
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
            make_test_item("item-nan", Some(Skill::Ear), Task::Dictation, f64::NAN),
            make_test_item("item-high", Some(Skill::Mouth), Task::Shadowing, 6.5),
            make_test_item("item-low", None, Task::Vocabulary, 0.5),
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
    fn validate_items_accepts_calibrated_difficulty_above_six() {
        let mut item = make_test_item("calibrated-c2-plus", Some(Skill::Ear), Task::Dictation, 6.3);

        item.calibrated = true;

        let report = validate_items(&[item]);

        assert!(report.issues.is_empty());
        assert_eq!(report.difficulty_counts[&Level::C2], 1);
    }

    #[test]
    fn validate_items_rejects_non_finite_calibrated_difficulty() {
        let mut item = make_test_item("calibrated-nan", Some(Skill::Ear), Task::Dictation, f64::NAN);

        item.calibrated = true;

        let report = validate_items(&[item]);

        assert!(report.issues.contains(&ItemBankValidationIssue::InvalidDifficulty {
            item_id: "calibrated-nan".to_string(),
        }));
    }

    #[test]
    fn validate_items_reports_duplicate_ids_only_once() {
        let items = vec![
            make_test_item("item-1", Some(Skill::Ear), Task::Dictation, 2.5),
            make_test_item("item-1", Some(Skill::Mouth), Task::Shadowing, 3.5),
            make_test_item("item-1", None, Task::Vocabulary, 4.5),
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
    fn validate_items_reports_invalid_discrimination() {
        let mut zero_discrimination = make_test_item("item-zero", Some(Skill::Mouth), Task::Shadowing, 3.0);
        zero_discrimination.discrimination = 0.0;

        let mut negative_discrimination = make_test_item("item-negative", Some(Skill::Mouth), Task::Shadowing, 3.0);
        negative_discrimination.discrimination = -1.0;

        let mut non_finite_discrimination = make_test_item("item-nan", Some(Skill::Mouth), Task::Shadowing, 3.0);
        non_finite_discrimination.discrimination = f64::NAN;

        let items = vec![zero_discrimination, negative_discrimination, non_finite_discrimination];

        let report = validate_items(&items);

        let invalid_count = report
            .issues
            .iter()
            .filter(|issue| matches!(issue, ItemBankValidationIssue::InvalidDiscrimination { .. }))
            .count();

        assert_eq!(invalid_count, 3);
    }

    #[test]
    fn validate_items_handles_empty_bank() {
        let report = validate_items(&[]);

        assert_eq!(report.total_items, 0);
        assert!(report.issues.is_empty());

        assert!(report.skill_counts.values().all(|count| *count == 0));
        assert!(report.difficulty_counts.values().all(|count| *count == 0));
    }

    #[test]
    fn parse_items_jsonl_skips_blank_lines() {
        let json = format!("\n{}\n   \n{}\n", valid_item_json("item-1"), valid_item_json("item-2"));

        let reader = std::io::Cursor::new(json);

        let items = parse_items_jsonl(reader).unwrap();

        assert_eq!(items.len(), 2);
        assert_eq!(items[0].id, "item-1");
        assert_eq!(items[1].id, "item-2");
    }

    #[test]
    fn parse_items_jsonl_preserves_line_numbers_after_blank_lines() {
        let json = format!("{}\n\n{{ invalid json }}", valid_item_json("item-1"));

        let reader = std::io::Cursor::new(json);

        let error = parse_items_jsonl(reader).unwrap_err();

        assert!(matches!(error, ItemBankParseError::InvalidJson { line: 3, .. }));
    }

    #[test]
    fn parse_items_jsonl_rejects_unknown_item_fields() {
        let json = valid_item_json("item-1").replace("\"licence\":\"CC0\"", "\"licence\":\"CC0\",\"licnse\":\"CC0\"");

        let reader = std::io::Cursor::new(json);

        let error = parse_items_jsonl(reader).unwrap_err();

        assert!(matches!(&error, ItemBankParseError::InvalidJson { line: 1, .. }));

        assert!(error.to_string().contains("licnse"));
    }

    #[test]
    fn parse_items_jsonl_rejects_unknown_content_fields() {
        let json = valid_item_json("item-1").replace(
            "\"audio\":\"cv/0412.mp3\"",
            "\"audio\":\"cv/0412.mp3\",\"audoi\":\"cv/0412.mp3\"",
        );

        let reader = std::io::Cursor::new(json);

        let error = parse_items_jsonl(reader).unwrap_err();

        assert!(matches!(&error, ItemBankParseError::InvalidJson { line: 1, .. }));

        assert!(error.to_string().contains("audoi"));
    }
}
