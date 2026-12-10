//! Decoding audio clips into words and their certainty using `whisper-rs`.
//!
//! This module provides the `WhisperModel` for transcribing 16 kHz mono WAV
//! audio files. It extracts the words and their token probabilities to measure
//! how clearly each word was spoken.

use crate::line::HeardWord;
use std::path::Path;
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

type TokenWithTimestamps<'a> = (&'a [u8], f32, Option<u32>, Option<u32>);

/// A loaded Whisper model ready to transcribe audio.
pub struct WhisperModel {
    ctx: WhisperContext,
}

impl WhisperModel {
    /// Loads a GGML Whisper model from the given file path.
    pub fn load(model_path: &str) -> Result<Self, String> {
        if !Path::new(model_path).exists() {
            return Err(format!(
                "Model file '{}' not found. Please check the path, use --model <file>, or download ggml-tiny.en.bin from whisper.cpp's models into models/.",
                model_path
            ));
        }

        whisper_rs::install_logging_hooks();
        let ctx_params = WhisperContextParameters::default();
        let ctx = WhisperContext::new_with_params(model_path, ctx_params)
            .map_err(|e| format!("Failed to create a new whisper context: {}", e))?;
        Ok(Self { ctx })
    }

    /// Transcribes a slice of 16 kHz mono audio samples.
    ///
    /// Returns a list of `HeardWord`s containing the text and certainty of each word.
    pub fn transcribe(&self, audio_samples: &[f32]) -> Result<Vec<HeardWord>, String> {
        let mut state = self
            .ctx
            .create_state()
            .map_err(|e| format!("Failed to create state: {}", e))?;

        let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        params.set_print_progress(false);
        params.set_print_special(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);
        params.set_initial_prompt("");
        params.set_suppress_nst(true);
        params.set_token_timestamps(true);

        state
            .full(params, audio_samples)
            .map_err(|e| format!("Failed to run model: {}", e))?;

        let num_segments = state.full_n_segments();
        let mut all_tokens_owned = Vec::new();

        for i in 0..num_segments {
            if let Some(segment) = state.get_segment(i) {
                let num_tokens = segment.n_tokens();
                for j in 0..num_tokens {
                    if let Some(token) = segment.get_token(j) {
                        if let Ok(token_bytes) = token.to_bytes() {
                            let bytes = token_bytes.to_vec();
                            let prob = token.token_probability();
                            let token_data = token.token_data();

                            let start_ms = u32::try_from(token_data.t0)
                                .ok()
                                .and_then(|timestamp| timestamp.checked_mul(10));

                            let end_ms = u32::try_from(token_data.t1)
                                .ok()
                                .and_then(|timestamp| timestamp.checked_mul(10));

                            all_tokens_owned.push((bytes, prob, start_ms, end_ms));
                        }
                    }
                }
            }
        }

        let token_refs: Vec<TokenWithTimestamps<'_>> = all_tokens_owned
            .iter()
            .map(|(bytes, probability, start_ms, end_ms)| (bytes.as_slice(), *probability, *start_ms, *end_ms))
            .collect();

        Ok(tokens_to_words_with_timestamps(&token_refs))
    }
}

/// Groups individual Whisper tokens into whole words and calculates their probability.
///
/// Punctuation marks are attached to the preceding word. The final word probability
/// is the minimum probability of its constituent alphanumeric tokens (ignoring the
/// probabilities of standalone punctuation tokens or Whisper special tokens).
pub fn tokens_to_words(tokens: &[(&[u8], f32)]) -> Vec<HeardWord> {
    let tokens_with_timestamps: Vec<_> = tokens
        .iter()
        .map(|(bytes, probability)| (*bytes, *probability, None, None))
        .collect();

    tokens_to_words_with_timestamps(&tokens_with_timestamps)
}

fn tokens_to_words_with_timestamps(tokens: &[TokenWithTimestamps<'_>]) -> Vec<HeardWord> {
    let mut words = Vec::new();
    let mut current_bytes = Vec::new();
    let mut current_p = f32::MAX;
    let mut has_alphanumeric_tokens = false;
    let mut current_start_ms = None;
    let mut current_end_ms = None;

    for (bytes, probability, start_ms, end_ms) in tokens {
        let bytes = *bytes;
        let probability = *probability;

        if bytes.starts_with(b"[_") || bytes.starts_with(b"<|") {
            continue;
        }

        let token_bytes = if bytes.starts_with(b" ") {
            if !current_bytes.is_empty() {
                words.push(HeardWord {
                    word: String::from_utf8_lossy(&current_bytes).into_owned(),
                    p: if has_alphanumeric_tokens {
                        Some(current_p as f64)
                    } else {
                        None
                    },
                    start_ms: current_start_ms,
                    end_ms: current_end_ms,
                });
            }

            current_bytes.clear();
            current_p = f32::MAX;
            has_alphanumeric_tokens = false;
            current_start_ms = None;
            current_end_ms = None;

            let mut first_non_space = 0;
            while first_non_space < bytes.len() && bytes[first_non_space] == b' ' {
                first_non_space += 1;
            }

            &bytes[first_non_space..]
        } else {
            bytes
        };

        current_bytes.extend_from_slice(token_bytes);

        if !token_bytes.is_empty() {
            if current_start_ms.is_none() {
                current_start_ms = *start_ms;
            }

            if end_ms.is_some() {
                current_end_ms = *end_ms;
            }
        }

        if String::from_utf8_lossy(bytes)
            .chars()
            .any(|character| character.is_alphanumeric())
        {
            current_p = current_p.min(probability);
            has_alphanumeric_tokens = true;
        }
    }

    if !current_bytes.is_empty() {
        words.push(HeardWord {
            word: String::from_utf8_lossy(&current_bytes).into_owned(),
            p: if has_alphanumeric_tokens {
                Some(current_p as f64)
            } else {
                None
            },
            start_ms: current_start_ms,
            end_ms: current_end_ms,
        });
    }

    words
}

/// Reads a WAV file from the given path and converts it to a slice of f32 samples.
///
/// Ensures the audio is exactly 1 channels (mono) and 16,000 Hz, which is required
/// by the Whisper model. It supports both 16-bit integer and 32-bit float formats.
pub fn read_audio_for_whisper(path: &str) -> Result<Vec<f32>, String> {
    let mut reader = hound::WavReader::open(path).map_err(|e| format!("Failed to open WAV: {}", e))?;
    let spec = reader.spec();

    if spec.channels != 1 {
        return Err(format!("Expected mono audio, got {} channels", spec.channels));
    }
    if spec.sample_rate != 16000 {
        return Err(format!("Expected 16000 Hz sample rate, got {} Hz", spec.sample_rate));
    }

    let samples = match spec.sample_format {
        hound::SampleFormat::Int => {
            if spec.bits_per_sample == 16 {
                let result: Result<Vec<i16>, _> = reader.samples::<i16>().collect();
                let raw = result.map_err(|e| format!("Failed to read samples: {}", e))?;
                raw.into_iter().map(|s| s as f32 / 32768.0).collect()
            } else {
                return Err(format!("Unsupported integer bit depth: {}", spec.bits_per_sample));
            }
        }
        hound::SampleFormat::Float => {
            if spec.bits_per_sample == 32 {
                let result: Result<Vec<f32>, _> = reader.samples::<f32>().collect();
                result.map_err(|e| format!("Failed to read samples: {}", e))?
            } else {
                return Err(format!("Unsupported float bit depth: {}", spec.bits_per_sample));
            }
        }
    };

    Ok(samples)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_grouped_into_words_with_minimum_certainty() {
        let tokens: Vec<(&[u8], f32)> = vec![
            (b"[_BEG_]", 0.84),
            (b" hello", 0.9),
            (b" world", 0.8),
            (b"!", 0.2),
            (b" doing", 0.4),
            (b"?", 0.99),
            (b"[_TT_240]", 0.22),
            (b" Museum", 0.95),
            (b",", 0.61),
        ];
        let words = tokens_to_words(&tokens);

        assert_eq!(words.len(), 4);

        assert_eq!(words[0].word, "hello");
        assert_eq!(words[0].p, Some(0.9_f32 as f64));

        assert_eq!(words[1].word, "world!");
        assert_eq!(words[1].p, Some(0.8_f32 as f64));

        assert_eq!(words[2].word, "doing?");
        assert_eq!(words[2].p, Some(0.4_f32 as f64));

        assert_eq!(words[3].word, "Museum,");
        assert_eq!(words[3].p, Some(0.95_f32 as f64));

        assert!(words.iter().all(|word| word.start_ms.is_none()));
        assert!(words.iter().all(|word| word.end_ms.is_none()));
    }

    #[test]
    fn tokens_are_grouped_into_words_with_timestamps() {
        let tokens: Vec<TokenWithTimestamps<'_>> = vec![
            (b" hel", 0.9, Some(100), Some(120)),
            (b"lo", 0.8, Some(120), Some(140)),
            (b" world", 0.95, Some(150), Some(170)),
            (b"!", 0.2, Some(170), Some(180)),
        ];

        let words = tokens_to_words_with_timestamps(&tokens);

        assert_eq!(words.len(), 2);

        assert_eq!(words[0].word, "hello");
        assert_eq!(words[0].p, Some(0.8_f32 as f64));
        assert_eq!(words[0].start_ms, Some(100));
        assert_eq!(words[0].end_ms, Some(140));

        assert_eq!(words[1].word, "world!");
        assert_eq!(words[1].p, Some(0.95_f32 as f64));
        assert_eq!(words[1].start_ms, Some(150));
        assert_eq!(words[1].end_ms, Some(180));
    }
}
