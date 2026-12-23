//! Batch transcription at a cloud provider instead of local Whisper.
//!
//! Two providers, both a single multipart upload that answers with word
//! timestamps (and, when asked, a speaker per word):
//!
//! - ElevenLabs Scribe — `POST /v1/speech-to-text`, `xi-api-key`, field `file`,
//!   words carry `type` (`word` / `spacing` / `audio_event`) and `speaker_id`.
//! - xAI Grok — `POST /v1/stt`, Bearer, `file` must be the *last* field,
//!   words carry an integer `speaker`.
//!
//! The words are grouped into lines and rendered with `llm::format_transcript`,
//! so the Markdown looks exactly like a local transcript, `**Speaker N:**`
//! labels included. Dictation never comes here.

use std::path::Path;
use std::time::Duration;

use serde::Deserialize;

use crate::config::AppConfig;
use crate::llm::TranscriptLine;

/// ElevenLabs' current batch model.
pub const SCRIBE_MODEL: &str = "scribe_v3";
/// xAI's batch model (also its default).
pub const GROK_STT_MODEL: &str = "grok-voice-transcribe-2.0";
/// xAI rejects larger uploads with 413; checked first so the user gets a reason.
const XAI_MAX_BYTES: u64 = 500 * 1024 * 1024;
/// ElevenLabs' limit is 5 GB; reading that into memory is not sensible either.
const ELEVEN_MAX_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// A long episode takes minutes at the provider; the request must outlive that.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(60 * 60);

/// A line ends at a pause this long…
const LINE_GAP_S: f32 = 1.0;
/// …or at a sentence end once it has run this long…
const LINE_SENTENCE_S: f32 = 6.0;
/// …and never runs longer than this.
const LINE_MAX_S: f32 = 20.0;

#[derive(Debug, Clone, PartialEq)]
pub enum Engine {
    ElevenLabs { key: String },
    Xai { key: String },
}

/// One recognised word with the provider's speaker id, unmapped.
#[derive(Debug, Clone, PartialEq)]
pub struct Word {
    pub start: f32,
    pub end: f32,
    pub text: String,
    pub speaker: Option<String>,
}

impl Engine {
    pub fn from_config(cfg: &AppConfig) -> Result<Engine, String> {
        match cfg.transcription_engine.as_str() {
            "elevenlabs" => {
                let key = cfg.elevenlabs_api_key.trim().to_string();
                if key.is_empty() {
                    return Err("No ElevenLabs API key for cloud transcription.".to_string());
                }
                Ok(Engine::ElevenLabs { key })
            }
            "xai" => {
                let key = cfg.xai_tts_key();
                if key.is_empty() {
                    return Err("No xAI API key for cloud transcription.".to_string());
                }
                Ok(Engine::Xai { key })
            }
            other => Err(format!("Not a cloud transcription engine: {other}")),
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Engine::ElevenLabs { .. } => "ElevenLabs Scribe",
            Engine::Xai { .. } => "xAI Grok",
        }
    }

    fn max_bytes(&self) -> u64 {
        match self {
            Engine::ElevenLabs { .. } => ELEVEN_MAX_BYTES,
            Engine::Xai { .. } => XAI_MAX_BYTES,
        }
    }
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(crate::podcast::USER_AGENT)
        .connect_timeout(Duration::from_secs(30))
        .timeout(REQUEST_TIMEOUT)
        .build()
        .map_err(|e| e.to_string())
}

/// `auto` → none; otherwise the ISO 639-1 code the settings store.
fn language_hint(cfg: &AppConfig) -> Option<String> {
    let lang = cfg.language.trim().to_lowercase();
    if lang.is_empty() || lang == "auto" {
        None
    } else {
        Some(lang)
    }
}

/// Uploads `path` and returns the transcript as `(lines, speakers)` ready for
/// `llm::format_transcript`. `speakers` is empty unless speaker labels are on.
pub async fn transcribe(
    engine: &Engine,
    cfg: &AppConfig,
    path: &Path,
) -> Result<(Vec<TranscriptLine>, Vec<Option<usize>>), String> {
    let size = tokio::fs::metadata(path)
        .await
        .map_err(|e| format!("Cannot read {}: {e}", path.display()))?
        .len();
    if size > engine.max_bytes() {
        return Err(format!(
            "{} accepts files up to {} MB; this one has {} MB.",
            engine.label(),
            engine.max_bytes() / (1024 * 1024),
            size / (1024 * 1024)
        ));
    }
    let bytes = tokio::fs::read(path)
        .await
        .map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("audio")
        .to_string();
    let file = reqwest::multipart::Part::bytes(bytes).file_name(file_name);
    let diarize = cfg.diarization_enabled;
    let language = language_hint(cfg);

    let words = match engine {
        Engine::ElevenLabs { key } => {
            let mut form = reqwest::multipart::Form::new()
                .text("model_id", SCRIBE_MODEL)
                .text("timestamps_granularity", "word")
                .text("tag_audio_events", "false")
                .text("diarize", diarize.to_string());
            if let Some(l) = language {
                form = form.text("language_code", l);
            }
            if diarize && cfg.speaker_count() > 0 {
                form = form.text("num_speakers", cfg.speaker_count().to_string());
            }
            let form = form.part("file", file);
            let resp = client()?
                .post("https://api.elevenlabs.io/v1/speech-to-text")
                .header("xi-api-key", key)
                .multipart(form)
                .send()
                .await
                .map_err(|e| format!("ElevenLabs: {e}"))?;
            let body = checked_body(resp, "ElevenLabs").await?;
            eleven_words(&body)?
        }
        Engine::Xai { key } => {
            // Option fields first: xAI may ignore fields that follow `file`.
            let mut form = reqwest::multipart::Form::new()
                .text("model", GROK_STT_MODEL)
                .text("diarize", diarize.to_string());
            if let Some(l) = language {
                form = form.text("language", l.clone()).text("format", "true");
            }
            let form = form.part("file", file);
            let resp = client()?
                .post("https://api.x.ai/v1/stt")
                .bearer_auth(key)
                .multipart(form)
                .send()
                .await
                .map_err(|e| format!("xAI: {e}"))?;
            let body = checked_body(resp, "xAI").await?;
            xai_words(&body)?
        }
    };

    let (lines, speaker_ids) = words_to_lines(&words);
    let speakers = if diarize {
        number_speakers(&speaker_ids)
    } else {
        Vec::new()
    };
    Ok((lines, speakers))
}

async fn checked_body(resp: reqwest::Response, who: &str) -> Result<String, String> {
    let status = resp.status();
    let body = resp
        .text()
        .await
        .map_err(|e| format!("{who}: reading the answer failed: {e}"))?;
    if status.is_success() {
        return Ok(body);
    }
    let detail = serde_json::from_str::<serde_json::Value>(&body)
        .ok()
        .and_then(|v| {
            let d = v
                .get("detail")
                .or_else(|| v.get("error"))
                .or_else(|| v.get("message"))
                .cloned()?;
            Some(match d {
                serde_json::Value::String(s) => s,
                serde_json::Value::Object(ref o) => o
                    .get("message")
                    .and_then(|m| m.as_str())
                    .map(str::to_string)
                    .unwrap_or_else(|| d.to_string()),
                other => other.to_string(),
            })
        })
        .unwrap_or_else(|| body.chars().take(300).collect());
    let hint = match status.as_u16() {
        401 | 403 => " (check the API key)",
        413 => " (file too large)",
        429 => " (rate limit or quota reached)",
        _ => "",
    };
    Err(format!(
        "{who} transcription failed: HTTP {status}{hint}: {detail}"
    ))
}

#[derive(Deserialize)]
struct ElevenAnswer {
    #[serde(default)]
    words: Vec<ElevenWord>,
    #[serde(default)]
    text: String,
}

#[derive(Deserialize)]
struct ElevenWord {
    text: String,
    #[serde(rename = "type", default)]
    kind: String,
    start: Option<f32>,
    end: Option<f32>,
    speaker_id: Option<String>,
}

fn eleven_words(body: &str) -> Result<Vec<Word>, String> {
    let a: ElevenAnswer =
        serde_json::from_str(body).map_err(|e| format!("ElevenLabs: unexpected answer: {e}"))?;
    let words: Vec<Word> = a
        .words
        .into_iter()
        .filter(|w| w.kind.is_empty() || w.kind == "word")
        .filter_map(|w| {
            let text = w.text.trim().to_string();
            if text.is_empty() {
                return None;
            }
            let start = w.start?;
            Some(Word {
                start,
                end: w.end.unwrap_or(start),
                text,
                speaker: w.speaker_id,
            })
        })
        .collect();
    if words.is_empty() && !a.text.trim().is_empty() {
        // No timings (should not happen with word granularity): keep the text.
        return Ok(vec![Word {
            start: 0.0,
            end: 0.0,
            text: a.text.trim().to_string(),
            speaker: None,
        }]);
    }
    Ok(words)
}

#[derive(Deserialize)]
struct XaiAnswer {
    #[serde(default)]
    words: Vec<XaiWord>,
    #[serde(default)]
    text: String,
}

#[derive(Deserialize)]
struct XaiWord {
    text: String,
    start: f32,
    end: f32,
    speaker: Option<i64>,
}

fn xai_words(body: &str) -> Result<Vec<Word>, String> {
    let a: XaiAnswer =
        serde_json::from_str(body).map_err(|e| format!("xAI: unexpected answer: {e}"))?;
    let words: Vec<Word> = a
        .words
        .into_iter()
        .filter_map(|w| {
            let text = w.text.trim().to_string();
            (!text.is_empty()).then(|| Word {
                start: w.start,
                end: w.end,
                text,
                speaker: w.speaker.map(|s| s.to_string()),
            })
        })
        .collect();
    if words.is_empty() && !a.text.trim().is_empty() {
        return Ok(vec![Word {
            start: 0.0,
            end: 0.0,
            text: a.text.trim().to_string(),
            speaker: None,
        }]);
    }
    Ok(words)
}

/// Appends a word, without a space before closing punctuation.
fn push_word(line: &mut String, word: &str) {
    let glue = word
        .chars()
        .next()
        .is_some_and(|c| matches!(c, ',' | '.' | '!' | '?' | ';' | ':' | ')' | '…'));
    if !line.is_empty() && !glue {
        line.push(' ');
    }
    line.push_str(word);
}

fn ends_sentence(text: &str) -> bool {
    text.trim_end_matches(['"', '\'', '»', '«', ')', '“', '”'])
        .ends_with(['.', '!', '?', '…'])
}

/// Groups words into transcript lines: a new line at every speaker change, at a
/// pause of [`LINE_GAP_S`], at a sentence end after [`LINE_SENTENCE_S`], and at
/// the latest after [`LINE_MAX_S`]. Returns the provider speaker id per line.
pub fn words_to_lines(words: &[Word]) -> (Vec<TranscriptLine>, Vec<Option<String>>) {
    let mut lines = Vec::new();
    let mut speakers = Vec::new();
    let mut cur: Option<(TranscriptLine, Option<String>)> = None;

    for w in words {
        if let Some((line, spk)) = cur.as_mut() {
            let long = w.end - line.start;
            let cut = *spk != w.speaker
                || w.start - line.end >= LINE_GAP_S
                || (ends_sentence(&line.text) && line.end - line.start >= LINE_SENTENCE_S)
                || long > LINE_MAX_S;
            if !cut {
                push_word(&mut line.text, &w.text);
                line.end = line.end.max(w.end);
                continue;
            }
            let (line, spk) = cur.take().expect("checked above");
            lines.push(line);
            speakers.push(spk);
        }
        cur = Some((
            TranscriptLine {
                start: w.start,
                end: w.end,
                text: w.text.clone(),
            },
            w.speaker.clone(),
        ));
    }
    if let Some((line, spk)) = cur {
        lines.push(line);
        speakers.push(spk);
    }
    (lines, speakers)
}

/// Maps provider speaker ids to 1, 2, … in order of first appearance, the
/// numbering `format_transcript` prints as `**Speaker N:**`. Lines without an
/// id stay unlabelled.
pub fn number_speakers(ids: &[Option<String>]) -> Vec<Option<usize>> {
    let mut seen: Vec<&str> = Vec::new();
    ids.iter()
        .map(|id| {
            let id = id.as_deref()?;
            let n = match seen.iter().position(|s| *s == id) {
                Some(i) => i + 1,
                None => {
                    seen.push(id);
                    seen.len()
                }
            };
            Some(n)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(start: f32, end: f32, text: &str, spk: Option<&str>) -> Word {
        Word {
            start,
            end,
            text: text.to_string(),
            speaker: spk.map(str::to_string),
        }
    }

    #[test]
    fn eleven_answer_drops_spacing_and_events() {
        let body = r#"{"language_code":"de","language_probability":0.98,"text":"Hallo Welt!",
            "words":[
              {"text":"Hallo","type":"word","logprob":-0.1,"start":0.0,"end":0.4,"speaker_id":"speaker_0"},
              {"text":" ","type":"spacing","logprob":0,"start":0.4,"end":0.5,"speaker_id":"speaker_0"},
              {"text":"(Lachen)","type":"audio_event","logprob":0,"start":0.5,"end":0.9,"speaker_id":"speaker_0"},
              {"text":"Welt!","type":"word","logprob":-0.1,"start":0.9,"end":1.2,"speaker_id":"speaker_1"}]}"#;
        let words = eleven_words(body).unwrap();
        assert_eq!(
            words,
            vec![
                w(0.0, 0.4, "Hallo", Some("speaker_0")),
                w(0.9, 1.2, "Welt!", Some("speaker_1"))
            ]
        );
    }

    #[test]
    fn xai_answer_reads_integer_speakers() {
        let body = r#"{"text":"Hi there","language":"en","duration":1.0,
            "words":[{"text":"Hi","start":0.1,"end":0.3,"speaker":0},{"text":"there","start":0.3,"end":0.6,"speaker":1}]}"#;
        let words = xai_words(body).unwrap();
        assert_eq!(words[0].speaker.as_deref(), Some("0"));
        assert_eq!(words[1].speaker.as_deref(), Some("1"));
        // Without diarization xAI sends no speaker at all.
        let plain = xai_words(
            r#"{"text":"x","language":"en","duration":1,"words":[{"text":"x","start":0,"end":1}]}"#,
        )
        .unwrap();
        assert_eq!(plain[0].speaker, None);
    }

    #[test]
    fn text_without_words_is_kept() {
        let words = xai_words(r#"{"text":"Only text","language":"en","duration":2}"#).unwrap();
        assert_eq!(words.len(), 1);
        assert_eq!(words[0].text, "Only text");
    }

    #[test]
    fn lines_break_at_speaker_change_and_pause() {
        let words = vec![
            w(0.0, 0.3, "Hallo", Some("a")),
            w(0.3, 0.6, "zusammen", Some("a")),
            w(0.6, 0.7, ",", Some("a")),
            w(0.8, 1.0, "Ja", Some("b")),
            w(2.5, 2.8, "Weiter", Some("b")),
        ];
        let (lines, spk) = words_to_lines(&words);
        let texts: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(texts, vec!["Hallo zusammen,", "Ja", "Weiter"]);
        assert_eq!(number_speakers(&spk), vec![Some(1), Some(2), Some(2)]);
    }

    #[test]
    fn lines_break_at_sentence_end_after_six_seconds() {
        let mut words = Vec::new();
        for i in 0..8 {
            let t = i as f32;
            let text = if i == 6 { "Ende." } else { "wort" };
            words.push(w(t, t + 0.9, text, None));
        }
        let (lines, _) = words_to_lines(&words);
        assert_eq!(lines.len(), 2);
        assert!(lines[0].text.ends_with("Ende."));
        assert_eq!(lines[1].start, 7.0);
    }

    #[test]
    fn lines_never_exceed_the_maximum() {
        let words: Vec<Word> = (0..60)
            .map(|i| w(i as f32 * 0.5, i as f32 * 0.5 + 0.4, "wort", None))
            .collect();
        let (lines, _) = words_to_lines(&words);
        assert!(lines.iter().all(|l| l.end - l.start <= LINE_MAX_S));
        assert!(lines.len() >= 2);
    }

    #[test]
    fn engine_needs_a_key() {
        let cfg = AppConfig {
            transcription_engine: "elevenlabs".to_string(),
            ..AppConfig::default()
        };
        assert!(Engine::from_config(&cfg).is_err());
        let cfg = AppConfig {
            transcription_engine: "xai".to_string(),
            llm_provider: "xai".to_string(),
            api_key: "k".to_string(),
            ..AppConfig::default()
        };
        assert_eq!(
            Engine::from_config(&cfg).unwrap(),
            Engine::Xai {
                key: "k".to_string()
            }
        );
    }
}
