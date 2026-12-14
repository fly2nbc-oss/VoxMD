//! Text-to-speech providers behind one interface: list voices, a sample to
//! listen to, speak a piece of text, check the key.
//!
//! - **ElevenLabs**: `xi-api-key`, `GET /v2/voices` (paged), `POST
//!   /v1/text-to-speech/{voice}` with `output_format=mp3_44100_128`, key check
//!   via `GET /v1/user/subscription`. Audio tags (`[whispers]`) only on Eleven
//!   v3/v4; those models reject SSML breaks, so pauses are silent MP3 frames
//!   added by `voice.rs`, not markup.
//! - **xAI Grok**: Bearer key, `GET /v1/tts/voices`, `POST /v1/tts` with
//!   `text`, `voice_id`, `language`, `output_format`. Not OpenAI-compatible.
//!   The answer is raw audio, or JSON with base64 `audio` — both are handled.
//!
//! Prices are fixed here (per 1 M characters, as published 2026-12) rather than
//! queried: neither provider has a price API. The frontend shows them as an
//! estimate and says so.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::config::AppConfig;

const ELEVEN_BASE: &str = "https://api.elevenlabs.io";
const XAI_BASE: &str = "https://api.x.ai";
/// Fixed so a repeated run of the same text sounds as alike as the provider allows.
const ELEVEN_SEED: u32 = 4711;
/// Characters per request. Far below every model's limit (v3: 5 000), so a
/// failed request costs little and progress moves in visible steps.
pub const MAX_CHARS_PER_REQUEST: usize = 2_500;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Voice {
    pub id: String,
    pub name: String,
    pub language: Option<String>,
    pub description: Option<String>,
    pub preview_url: Option<String>,
}

/// A speech model the account can use, as the provider lists it.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TtsModel {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Provider {
    ElevenLabs { key: String, model: String },
    Xai { key: String },
}

/// One HTTP client for all TTS calls: long timeout (a 2 500-character piece
/// takes a while), same User-Agent as the rest of the app.
pub fn http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(crate::podcast::USER_AGENT)
        .connect_timeout(Duration::from_secs(30))
        .timeout(Duration::from_secs(300))
        .build()
        .map_err(|e| e.to_string())
}

impl Provider {
    pub fn from_config(cfg: &AppConfig) -> Result<Provider, String> {
        match cfg.tts_provider.as_str() {
            "xai" => {
                let key = cfg.xai_tts_key();
                if key.is_empty() {
                    return Err("No xAI API key for narration (Settings ▸ Narrate).".to_string());
                }
                Ok(Provider::Xai { key })
            }
            _ => {
                let key = cfg.elevenlabs_api_key.trim().to_string();
                if key.is_empty() {
                    return Err(
                        "No ElevenLabs API key for narration (Settings ▸ Narrate).".to_string()
                    );
                }
                let model = match cfg.elevenlabs_model.trim() {
                    "" => "eleven_v4".to_string(),
                    m => m.to_string(),
                };
                Ok(Provider::ElevenLabs { key, model })
            }
        }
    }

    /// `elevenlabs:eleven_v4` / `xai` — part of the piece cache key, so a model
    /// change never reuses audio from another model.
    pub fn id(&self) -> String {
        match self {
            Provider::ElevenLabs { model, .. } => format!("elevenlabs:{model}"),
            Provider::Xai { .. } => "xai".to_string(),
        }
    }

    /// Text-to-speech models from the provider's own list. xAI has a single
    /// speech model and no list, so it returns none.
    pub async fn list_models(&self, http: &reqwest::Client) -> Result<Vec<TtsModel>, String> {
        match self {
            Provider::ElevenLabs { key, .. } => {
                let resp = http
                    .get(format!("{ELEVEN_BASE}/v1/models"))
                    .header("xi-api-key", key)
                    .send()
                    .await
                    .map_err(|e| format!("ElevenLabs: {e}"))?;
                let status = resp.status();
                let body = resp.text().await.map_err(|e| format!("ElevenLabs: {e}"))?;
                if !status.is_success() {
                    return Err(format!("ElevenLabs: HTTP {}", status.as_u16()));
                }
                Ok(parse_eleven_models(&body))
            }
            Provider::Xai { .. } => Ok(Vec::new()),
        }
    }

    pub async fn list_voices(&self, http: &reqwest::Client) -> Result<Vec<Voice>, String> {
        match self {
            Provider::ElevenLabs { key, .. } => eleven_voices(http, key).await,
            Provider::Xai { key } => xai_voices(http, key).await,
        }
    }

    /// Speaks `text` with `voice_id`; returns MP3 bytes.
    pub async fn synthesize(
        &self,
        http: &reqwest::Client,
        voice_id: &str,
        text: &str,
        language: &str,
    ) -> Result<Vec<u8>, String> {
        match self {
            Provider::ElevenLabs { key, model } => {
                let mut body = serde_json::json!({
                    "text": text,
                    "model_id": model,
                    "seed": ELEVEN_SEED,
                });
                // Multilingual v2 rejects language_code; the others use it as a hint.
                if let Some(code) = iso_639_1(language) {
                    if model != "eleven_multilingual_v2" {
                        body["language_code"] = serde_json::Value::String(code);
                    }
                }
                let url = format!(
                    "{ELEVEN_BASE}/v1/text-to-speech/{}?output_format=mp3_44100_128",
                    urlencode(voice_id)
                );
                let resp = http
                    .post(url)
                    .header("xi-api-key", key)
                    .json(&body)
                    .send()
                    .await
                    .map_err(|e| format!("ElevenLabs: {e}"))?;
                audio_body(resp, "ElevenLabs").await
            }
            Provider::Xai { key } => {
                let body = serde_json::json!({
                    "text": text,
                    "voice_id": voice_id,
                    "language": xai_language(language),
                    "output_format": { "codec": "mp3", "sample_rate": 44100, "bit_rate": 128000 },
                });
                let resp = http
                    .post(format!("{XAI_BASE}/v1/tts"))
                    .bearer_auth(key)
                    .json(&body)
                    .send()
                    .await
                    .map_err(|e| format!("xAI: {e}"))?;
                audio_body(resp, "xAI").await
            }
        }
    }

    /// A short sample: ElevenLabs' own preview file where there is one,
    /// otherwise one spoken sentence (which costs a few characters).
    pub async fn preview(
        &self,
        http: &reqwest::Client,
        voice_id: &str,
        preview_url: Option<&str>,
        language: &str,
        sample_text: &str,
    ) -> Result<Vec<u8>, String> {
        if let (Provider::ElevenLabs { .. }, Some(url)) = (self, preview_url) {
            if url.starts_with("https://") {
                let resp = http.get(url).send().await.map_err(|e| e.to_string())?;
                return audio_body(resp, "ElevenLabs").await;
            }
        }
        self.synthesize(http, voice_id, sample_text, language).await
    }

    /// Checks the key with the cheapest call each provider has.
    pub async fn verify(&self, http: &reqwest::Client) -> Result<String, String> {
        match self {
            Provider::ElevenLabs { key, .. } => {
                #[derive(Deserialize)]
                struct Sub {
                    #[serde(default)]
                    tier: String,
                    #[serde(default)]
                    character_count: u64,
                    #[serde(default)]
                    character_limit: u64,
                }
                let resp = http
                    .get(format!("{ELEVEN_BASE}/v1/user/subscription"))
                    .header("xi-api-key", key)
                    .send()
                    .await
                    .map_err(|e| e.to_string())?;
                let sub: Sub = json_body(resp, "ElevenLabs").await?;
                Ok(format!(
                    "ElevenLabs {}: {} of {} characters used this period.",
                    sub.tier, sub.character_count, sub.character_limit
                ))
            }
            Provider::Xai { .. } => {
                let n = self.list_voices(http).await?.len();
                Ok(format!("xAI: key accepted, {n} voices available."))
            }
        }
    }

    /// Wraps the text in the speech tags this provider understands; others are
    /// dropped rather than read aloud.
    pub fn apply_tags(&self, tags: &[String], text: &str) -> String {
        match self {
            Provider::ElevenLabs { model, .. } if supports_audio_tags(model) => {
                let mut out = String::new();
                for tag in tags {
                    let tag = clean_tag(tag);
                    if !tag.is_empty() {
                        out.push_str(&format!("[{tag}] "));
                    }
                }
                out.push_str(text);
                out
            }
            Provider::ElevenLabs { .. } => text.to_string(),
            Provider::Xai { .. } => {
                let mut prefix = String::new();
                let mut open = Vec::new();
                for tag in tags.iter().map(|t| clean_tag(t)) {
                    match tag.as_str() {
                        "whispers" | "whisper" => open.push("whisper"),
                        "slow" => open.push("slow"),
                        "soft" | "calm" => open.push("soft"),
                        "emphasis" => open.push("emphasis"),
                        "laughs" | "laugh" => prefix.push_str("[laugh] "),
                        "sighs" | "sigh" => prefix.push_str("[sigh] "),
                        _ => {}
                    }
                }
                open.dedup();
                let mut out = prefix;
                for t in &open {
                    out.push_str(&format!("<{t}>"));
                }
                out.push_str(text);
                for t in open.iter().rev() {
                    out.push_str(&format!("</{t}>"));
                }
                out
            }
        }
    }
}

/// The TTS-capable entries of ElevenLabs' `/v1/models` answer.
fn parse_eleven_models(body: &str) -> Vec<TtsModel> {
    #[derive(Deserialize)]
    struct M {
        model_id: String,
        #[serde(default)]
        name: String,
        #[serde(default)]
        can_do_text_to_speech: bool,
    }
    serde_json::from_str::<Vec<M>>(body)
        .unwrap_or_default()
        .into_iter()
        .filter(|m| m.can_do_text_to_speech)
        .map(|m| TtsModel {
            name: if m.name.trim().is_empty() {
                m.model_id.clone()
            } else {
                m.name
            },
            id: m.model_id,
        })
        .collect()
}

/// Eleven v3 and later (and their variants) take audio tags; the older
/// models would read them aloud. Read from the id, so a model released after
/// this build (eleven_v5 …) works without an update.
fn supports_audio_tags(model: &str) -> bool {
    model
        .strip_prefix("eleven_v")
        .map(|rest| {
            rest.chars()
                .take_while(|c| c.is_ascii_digit())
                .collect::<String>()
        })
        .and_then(|n| n.parse::<u32>().ok())
        .is_some_and(|n| n >= 3)
}

fn clean_tag(tag: &str) -> String {
    tag.trim()
        .trim_matches(['[', ']', '<', '>'])
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '-')
        .collect::<String>()
        .trim()
        .to_lowercase()
}

fn iso_639_1(language: &str) -> Option<String> {
    let code = language.split(['-', '_']).next()?.trim().to_lowercase();
    (code.len() == 2 && code.chars().all(|c| c.is_ascii_lowercase())).then_some(code)
}

/// Grok wants BCP-47 for a few languages and two letters for the rest.
fn xai_language(language: &str) -> String {
    match iso_639_1(language).as_deref() {
        None => "auto".to_string(),
        Some("pt") => "pt-PT".to_string(),
        Some("es") => "es-ES".to_string(),
        Some("ar") => "ar-SA".to_string(),
        Some(code) => code.to_string(),
    }
}

fn urlencode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// A provider error as one readable line, without the whole JSON body.
async fn error_text(resp: reqwest::Response, who: &str) -> String {
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    let detail = serde_json::from_str::<serde_json::Value>(&body)
        .ok()
        .and_then(|v| {
            let d = v.get("detail").or_else(|| v.get("error")).cloned()?;
            Some(match d {
                serde_json::Value::String(s) => s,
                serde_json::Value::Object(o) => o
                    .get("message")
                    .and_then(|m| m.as_str())
                    .map(str::to_string)
                    .unwrap_or_else(|| serde_json::Value::Object(o).to_string()),
                other => other.to_string(),
            })
        })
        .unwrap_or_else(|| body.chars().take(300).collect());
    format!("{who}: HTTP {} {}", status.as_u16(), detail.trim())
}

async fn audio_body(resp: reqwest::Response, who: &str) -> Result<Vec<u8>, String> {
    if !resp.status().is_success() {
        return Err(error_text(resp, who).await);
    }
    let json = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|ct| ct.contains("json"));
    let bytes = resp.bytes().await.map_err(|e| format!("{who}: {e}"))?;
    if json {
        let v: serde_json::Value =
            serde_json::from_slice(&bytes).map_err(|e| format!("{who}: {e}"))?;
        let b64 = v
            .get("audio")
            .and_then(|a| a.as_str())
            .ok_or_else(|| format!("{who}: answer has no audio"))?;
        return base64_decode(b64).ok_or_else(|| format!("{who}: audio is not valid base64"));
    }
    if bytes.is_empty() {
        return Err(format!("{who}: empty audio"));
    }
    Ok(bytes.to_vec())
}

async fn json_body<T: for<'de> Deserialize<'de>>(
    resp: reqwest::Response,
    who: &str,
) -> Result<T, String> {
    if !resp.status().is_success() {
        return Err(error_text(resp, who).await);
    }
    resp.json::<T>().await.map_err(|e| format!("{who}: {e}"))
}

async fn eleven_voices(http: &reqwest::Client, key: &str) -> Result<Vec<Voice>, String> {
    #[derive(Deserialize)]
    struct Page {
        #[serde(default)]
        voices: Vec<V>,
        #[serde(default)]
        has_more: bool,
        #[serde(default)]
        next_page_token: Option<String>,
    }
    #[derive(Deserialize)]
    struct V {
        voice_id: String,
        #[serde(default)]
        name: String,
        #[serde(default)]
        description: Option<String>,
        #[serde(default)]
        preview_url: Option<String>,
        #[serde(default)]
        labels: std::collections::HashMap<String, String>,
    }
    let mut out = Vec::new();
    let mut token: Option<String> = None;
    // Bounded: a library of 1 000 voices is already more than a picker can show.
    for _ in 0..10 {
        let mut req = http
            .get(format!("{ELEVEN_BASE}/v2/voices"))
            .header("xi-api-key", key)
            .query(&[("page_size", "100")]);
        if let Some(t) = &token {
            req = req.query(&[("next_page_token", t.as_str())]);
        }
        let resp = req.send().await.map_err(|e| e.to_string())?;
        let page: Page = json_body(resp, "ElevenLabs").await?;
        out.extend(page.voices.into_iter().map(|v| {
            let mut desc: Vec<String> = ["gender", "age", "accent", "descriptive", "use_case"]
                .iter()
                .filter_map(|k| v.labels.get(*k).cloned())
                .collect();
            if let Some(d) = v.description.filter(|d| !d.trim().is_empty()) {
                if desc.is_empty() {
                    desc.push(d);
                }
            }
            Voice {
                id: v.voice_id,
                name: v.name,
                language: v.labels.get("language").cloned(),
                description: (!desc.is_empty()).then(|| desc.join(", ")),
                preview_url: v.preview_url,
            }
        }));
        match (page.has_more, page.next_page_token) {
            (true, Some(t)) => token = Some(t),
            _ => break,
        }
    }
    out.sort_by_key(|v| v.name.to_lowercase());
    Ok(out)
}

async fn xai_voices(http: &reqwest::Client, key: &str) -> Result<Vec<Voice>, String> {
    #[derive(Deserialize)]
    struct List {
        #[serde(default)]
        voices: Vec<V>,
    }
    #[derive(Deserialize)]
    struct V {
        voice_id: String,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        language: Option<String>,
    }
    let resp = http
        .get(format!("{XAI_BASE}/v1/tts/voices"))
        .bearer_auth(key)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let list: List = json_body(resp, "xAI").await?;
    let mut out: Vec<Voice> = list
        .voices
        .into_iter()
        .map(|v| Voice {
            name: v.name.unwrap_or_else(|| v.voice_id.clone()),
            id: v.voice_id,
            language: v.language,
            description: None,
            preview_url: None,
        })
        .collect();
    out.sort_by_key(|v| v.name.to_lowercase());
    Ok(out)
}

fn base64_decode(s: &str) -> Option<Vec<u8>> {
    fn val(c: u8) -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        } as u32)
    }
    let clean: Vec<u8> = s
        .bytes()
        .filter(|b| !b.is_ascii_whitespace() && *b != b'=')
        .collect();
    let mut out = Vec::with_capacity(clean.len() * 3 / 4);
    for chunk in clean.chunks(4) {
        let mut acc = 0u32;
        for (i, &c) in chunk.iter().enumerate() {
            acc |= val(c)? << (18 - 6 * i);
        }
        let bytes = [(acc >> 16) as u8, (acc >> 8) as u8, acc as u8];
        let n = match chunk.len() {
            4 => 3,
            3 => 2,
            2 => 1,
            _ => return None,
        };
        out.extend_from_slice(&bytes[..n]);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eleven(model: &str) -> Provider {
        Provider::ElevenLabs {
            key: "k".into(),
            model: model.into(),
        }
    }

    #[test]
    fn tags_only_where_the_model_takes_them() {
        let tags = vec!["whispers".to_string(), " [Excited] ".to_string()];
        assert_eq!(
            eleven("eleven_v4").apply_tags(&tags, "Hallo."),
            "[whispers] [excited] Hallo."
        );
        assert_eq!(
            eleven("eleven_flash_v2_5").apply_tags(&tags, "Hallo."),
            "Hallo."
        );
        let xai = Provider::Xai { key: "k".into() };
        assert_eq!(
            xai.apply_tags(&["whispers".into(), "laughs".into(), "sad".into()], "Hi."),
            "[laugh] <whisper>Hi.</whisper>"
        );
    }

    #[test]
    fn languages_map_per_provider() {
        assert_eq!(iso_639_1("de-DE").as_deref(), Some("de"));
        assert_eq!(iso_639_1("auto"), None);
        assert_eq!(xai_language("auto"), "auto");
        assert_eq!(xai_language("es"), "es-ES");
        assert_eq!(xai_language("de"), "de");
    }

    #[test]
    fn base64_round_trip() {
        assert_eq!(base64_decode("aGVsbG8=").unwrap(), b"hello");
        assert_eq!(base64_decode("aGk").unwrap(), b"hi");
        assert!(base64_decode("a*bc").is_none());
    }

    #[test]
    fn voice_ids_are_escaped() {
        assert_eq!(urlencode("abc/../x"), "abc%2F..%2Fx");
    }

    #[test]
    fn eleven_model_list_keeps_speech_models_and_newer_tag_models() {
        let body = r#"[
            {"model_id":"eleven_v4","name":"Eleven v4","can_do_text_to_speech":true},
            {"model_id":"eleven_english_sts_v2","name":"STS","can_do_text_to_speech":false},
            {"model_id":"eleven_flash_v2_5","name":"","can_do_text_to_speech":true}
        ]"#;
        let m = parse_eleven_models(body);
        assert_eq!(m.len(), 2);
        assert_eq!(m[1].name, "eleven_flash_v2_5");
        assert!(parse_eleven_models("not json").is_empty());
        assert!(supports_audio_tags("eleven_v5"));
        assert!(supports_audio_tags("eleven_v3"));
        assert!(!supports_audio_tags("eleven_multilingual_v2"));
        assert!(!supports_audio_tags("eleven_flash_v2_5"));
    }
}
