//! Narration ("Vertonen"): text in, MP3 out.
//!
//! Two steps, like the ReVox prototype:
//! 1. **Stage directions** (`build_script`): who speaks which passage and how
//!    (tags, pauses). With an LLM configured it directs; without one, a
//!    labelled VoxMD transcript or plain paragraphs are split deterministically.
//!    The result is saved next to the text as `<stem>.voxmd-voice.json`, so
//!    step 2 can be repeated or edited without a new analysis.
//! 2. **Voicing** (`run`): each segment is spoken by its speaker's voice, in
//!    pieces of at most `tts::MAX_CHARS_PER_REQUEST` characters. Finished pieces
//!    are cached in a hidden folder next to the output, keyed by provider,
//!    voice, language and text, so a cancelled or failed run resumes without
//!    paying twice. The pieces are joined frame by frame (`mp3.rs`) with silent
//!    frames for the pauses; the cache is removed after success. After a failed
//!    or cancelled run `export_parts` joins what is there into a separate file.
//!
//! The output never overwrites a file VoxMD did not write: `<stem>.mp3` when it
//! is free (or is the file a previous run recorded in the script), otherwise
//! `<stem> (VoxMD).mp3`. A local recording and its transcript often share a
//! stem, and the original audio must never be replaced by its narration.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use std::io::Write as _;

use futures::StreamExt as _;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter};

use crate::config::AppConfig;
use crate::llm;
use crate::mp3;
use crate::tts::{self, Provider};

static VOICING: AtomicBool = AtomicBool::new(false);
static CANCEL: AtomicBool = AtomicBool::new(false);
/// Cancels the stage directions (`build_script`), which run outside the slot.
static DIRECT_CANCEL: AtomicBool = AtomicBool::new(false);

const SCRIPT_SUFFIX: &str = ".voxmd-voice.json";
/// Characters per LLM call for the directions. The answer repeats the text
/// verbatim plus JSON, so it is about twice the input in tokens.
/// Text per LLM call. Small enough that the model's answer (the same text
/// again as JSON, plus tags) stays well inside its output budget — a cut-off
/// answer is invalid JSON and costs a retry.
const DIRECT_PART_CHARS: usize = 8_000;
/// Tries per part before it falls back to the plain split.
const DIRECT_ATTEMPTS: usize = 3;
/// A directed part must keep at least this share of the letters and digits of
/// its text; below that the model summarised or dropped passages.
const MIN_COVERAGE: f64 = 0.8;
/// Requests in flight at once while speaking. ElevenLabs allows 2–15 by plan;
/// above the limit it answers 429, which `synthesize_with_retry` waits out.
const SPEAK_CONCURRENCY: usize = 3;
/// Tries per piece, with waits of 2, 5, 10, 20, 40 s between them.
const SPEAK_ATTEMPTS: usize = 6;
const LEAD_IN_MS: u32 = 300;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Speaker {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub voice_id: Option<String>,
    #[serde(default)]
    pub voice_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    pub speaker: String,
    pub text: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default = "default_pause")]
    pub pause_after_ms: u32,
}

fn default_pause() -> u32 {
    400
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VoiceScript {
    #[serde(default = "one")]
    pub version: u32,
    /// ISO 639-1 or `auto`.
    #[serde(default = "auto")]
    pub language: String,
    pub speakers: Vec<Speaker>,
    pub segments: Vec<Segment>,
    /// `single`: every segment in `single_voice_id`; `perSpeaker`: each speaker's voice.
    #[serde(default = "per_speaker")]
    pub voice_mode: String,
    #[serde(default)]
    pub single_voice_id: Option<String>,
    #[serde(default)]
    pub single_voice_name: Option<String>,
    /// Provider the voice ids belong to (`elevenlabs` / `xai`).
    #[serde(default)]
    pub provider: String,
    /// The file a previous run wrote; it may be overwritten by the next one.
    #[serde(default)]
    pub output_file: Option<String>,
    /// `llm` or `plain`: how the directions were made.
    #[serde(default)]
    pub made_by: String,
    /// Parts of an `llm` script the model could not direct (after
    /// `DIRECT_ATTEMPTS`), split plainly instead.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub plain_parts: usize,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

fn one() -> u32 {
    1
}
fn auto() -> String {
    "auto".to_string()
}
fn per_speaker() -> String {
    "perSpeaker".to_string()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenedText {
    pub path: String,
    pub title: String,
    pub text: String,
    pub chars: usize,
    pub script: Option<VoiceScript>,
    pub script_path: String,
}

pub fn script_path_for(text_path: &Path) -> PathBuf {
    let stem = text_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("text");
    text_path.with_file_name(format!("{stem}{SCRIPT_SUFFIX}"))
}

/// Reads a text and the directions saved next to it, if any.
pub fn open_text(path: &Path) -> Result<OpenedText, String> {
    let raw = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let text = narration_text(&raw);
    if text.trim().is_empty() {
        return Err("The file contains no text to narrate.".to_string());
    }
    let script_path = script_path_for(path);
    let script = std::fs::read_to_string(&script_path)
        .ok()
        .and_then(|s| serde_json::from_str::<VoiceScript>(&s).ok());
    let title = title_of(&raw).unwrap_or_else(|| {
        path.file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string()
    });
    Ok(OpenedText {
        path: path.display().to_string(),
        title,
        chars: text.chars().count(),
        text,
        script,
        script_path: script_path.display().to_string(),
    })
}

pub fn save_script(text_path: &Path, script: &VoiceScript) -> Result<String, String> {
    let path = script_path_for(text_path);
    let json = serde_json::to_string_pretty(script).map_err(|e| e.to_string())?;
    std::fs::write(&path, json).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path.display().to_string())
}

fn title_of(raw: &str) -> Option<String> {
    raw.lines()
        .find_map(|l| l.strip_prefix("# "))
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
}

/// The part of a file that is read aloud.
///
/// A VoxMD Markdown file narrates its transcript (`## Transcript` to the end)
/// when it has one; anything else is read as a whole. Timestamps are removed,
/// speaker labels kept (the directions need them).
pub fn narration_text(raw: &str) -> String {
    let body = match raw.find("\n## Transcript") {
        Some(i) => {
            let rest = &raw[i + 1..];
            rest.split_once('\n').map(|x| x.1).unwrap_or("")
        }
        None => raw,
    };
    body.lines()
        .map(|l| strip_timestamp(l.trim_end()))
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

fn strip_timestamp(line: &str) -> &str {
    let t = line.trim_start();
    let b = t.as_bytes();
    // [HH:MM:SS] or [MM:SS]
    if b.first() == Some(&b'[') {
        if let Some(end) = t.find(']') {
            let inner = &t[1..end];
            if !inner.is_empty() && inner.chars().all(|c| c.is_ascii_digit() || c == ':') {
                return t[end + 1..].trim_start();
            }
        }
    }
    line
}

/// `**Speaker 2:** text` → (`Speaker 2`, `text`).
fn speaker_label(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix("**")?;
    let end = rest.find(":**")?;
    let name = rest[..end].trim();
    if name.is_empty() || name.len() > 40 {
        return None;
    }
    Some((name, rest[end + 3..].trim_start()))
}

/// Directions without an LLM: labelled lines keep their speakers; plain text
/// is one narrator, a segment per paragraph, headings with a longer pause.
pub fn plain_script(text: &str, language: &str) -> VoiceScript {
    let mut speakers: Vec<Speaker> = Vec::new();
    let mut segments: Vec<Segment> = Vec::new();
    let id_for = |name: &str, speakers: &mut Vec<Speaker>| -> String {
        if let Some(s) = speakers.iter().find(|s| s.name == name) {
            return s.id.clone();
        }
        let id = format!("S{}", speakers.len() + 1);
        speakers.push(Speaker {
            id: id.clone(),
            name: name.to_string(),
            description: String::new(),
            voice_id: None,
            voice_name: None,
        });
        id
    };
    let mut current: Option<String> = None;
    let mut buf = String::new();

    let flush =
        |speaker: &Option<String>, buf: &mut String, pause: u32, segs: &mut Vec<Segment>| {
            let text = buf.trim();
            if let (Some(sp), false) = (speaker, text.is_empty()) {
                segs.push(Segment {
                    speaker: sp.clone(),
                    text: text.to_string(),
                    tags: Vec::new(),
                    pause_after_ms: pause,
                });
            }
            buf.clear();
        };

    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            flush(&current, &mut buf, 400, &mut segments);
            continue;
        }
        if let Some((name, rest)) = speaker_label(line) {
            let id = id_for(name, &mut speakers);
            if current.as_deref() != Some(id.as_str()) {
                flush(&current, &mut buf, 600, &mut segments);
                current = Some(id);
            }
            push_text(&mut buf, rest);
            continue;
        }
        if let Some(heading) = line.strip_prefix('#') {
            flush(&current, &mut buf, 400, &mut segments);
            let id = current
                .clone()
                .unwrap_or_else(|| id_for("Narrator", &mut speakers));
            current = Some(id);
            buf.push_str(heading.trim_start_matches('#').trim());
            flush(&current, &mut buf, 1000, &mut segments);
            continue;
        }
        if current.is_none() {
            current = Some(id_for("Narrator", &mut speakers));
        }
        let clean = line.trim_start_matches(['-', '*', '>', ' ']);
        push_text(&mut buf, clean);
        if buf.len() > 1500 {
            flush(&current, &mut buf, 300, &mut segments);
        }
    }
    flush(&current, &mut buf, 400, &mut segments);

    VoiceScript {
        version: 1,
        language: language.to_string(),
        speakers,
        segments,
        voice_mode: per_speaker(),
        single_voice_id: None,
        single_voice_name: None,
        provider: String::new(),
        output_file: None,
        made_by: "plain".to_string(),
        plain_parts: 0,
    }
}

fn push_text(buf: &mut String, text: &str) {
    if !buf.is_empty() {
        buf.push(' ');
    }
    buf.push_str(text.replace("**", "").trim());
}

/// Splits at line boundaries into parts of at most `max` bytes (a line longer
/// than that stays whole).
fn split_parts(text: &str, max: usize) -> Vec<String> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    for line in text.lines() {
        if !cur.is_empty() && cur.len() + line.len() + 1 > max {
            parts.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push('\n');
        }
        cur.push_str(line);
    }
    if !cur.trim().is_empty() {
        parts.push(cur);
    }
    parts
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DirectedPart {
    #[serde(default)]
    language: Option<String>,
    #[serde(default)]
    speakers: Vec<Speaker>,
    #[serde(default)]
    segments: Vec<Segment>,
}

/// The JSON object in a model answer, tolerating code fences and chatter.
fn parse_directed(answer: &str) -> Result<DirectedPart, String> {
    let start = answer.find('{').ok_or("The model returned no JSON.")?;
    let end = answer.rfind('}').ok_or("The model returned no JSON.")?;
    serde_json::from_str(&answer[start..=end])
        .map_err(|e| format!("The model's directions are not valid JSON: {e}"))
}

/// Letters and digits that would be spoken: speaker labels and timestamps do
/// not count, so a model dropping them is not penalised.
fn spoken_len(text: &str) -> usize {
    text.lines()
        .map(|line| {
            let line = strip_timestamp(line.trim());
            let line = speaker_label(line).map_or(line, |(_, rest)| rest);
            line.chars().filter(|c| c.is_alphanumeric()).count()
        })
        .sum()
}

/// Share of the part's spoken text that survived in the segments.
fn coverage(part: &str, segments: &[Segment]) -> f64 {
    let want = spoken_len(part);
    if want == 0 {
        return 1.0;
    }
    let got: usize = segments.iter().map(|s| spoken_len(&s.text)).sum();
    got as f64 / want as f64
}

/// A part the model could not direct, split like `plain_script` and mapped
/// onto the speakers found so far (same name → same id; unlabelled prose goes
/// to the first speaker).
fn plain_part(part: &str, language: &str, speakers: &mut Vec<Speaker>) -> Vec<Segment> {
    let plain = plain_script(part, language);
    let mut map: Vec<(String, String)> = Vec::new();
    for sp in &plain.speakers {
        let found = speakers
            .iter()
            .find(|s| s.name.eq_ignore_ascii_case(&sp.name))
            .or_else(|| (sp.name == "Narrator").then(|| speakers.first()).flatten())
            .map(|s| s.id.clone());
        let id = found.unwrap_or_else(|| {
            let mut n = speakers.len() + 1;
            while speakers.iter().any(|s| s.id == format!("P{n}")) {
                n += 1;
            }
            let id = format!("P{n}");
            speakers.push(Speaker {
                id: id.clone(),
                ..sp.clone()
            });
            id
        });
        map.push((sp.id.clone(), id));
    }
    plain
        .segments
        .into_iter()
        .map(|mut seg| {
            if let Some((_, to)) = map.iter().find(|(from, _)| *from == seg.speaker) {
                seg.speaker = to.clone();
            }
            seg
        })
        .collect()
}

/// Cache of directed parts next to the text, so a cancelled or failed run over
/// a long text resumes instead of paying for every part again. Keyed by
/// endpoint, model and part text; removed once the whole script is made.
fn directions_cache(text_path: &Path) -> PathBuf {
    let stem = text_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("text");
    text_path.with_file_name(format!(".{stem}.voxmd-directions"))
}

fn part_key(cfg: &AppConfig, part: &str) -> String {
    let mut h = Sha256::new();
    for x in [cfg.api_base_url.trim(), cfg.api_model.trim(), part] {
        h.update(x.as_bytes());
        h.update([0u8]);
    }
    h.finalize()
        .iter()
        .take(16)
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// One part, directed by the model, retried when the answer is broken or
/// leaves out too much. `Ok(None)` after `DIRECT_ATTEMPTS` failures.
async fn direct_part(
    cfg: &AppConfig,
    known: &str,
    part: &str,
    index: usize,
    total: usize,
) -> Result<Option<DirectedPart>, String> {
    let mut last = String::new();
    for attempt in 0..DIRECT_ATTEMPTS {
        if DIRECT_CANCEL.load(Ordering::SeqCst) {
            return Err("Cancelled.".to_string());
        }
        if attempt > 0 {
            tokio::time::sleep(std::time::Duration::from_secs(2 * attempt as u64)).await;
        }
        let answer = match llm::direct_script_part(cfg, known, part, index, total).await {
            Ok(a) => a,
            Err(e) => {
                last = e;
                continue;
            }
        };
        match parse_directed(&answer) {
            Ok(d) if coverage(part, &d.segments) >= MIN_COVERAGE => return Ok(Some(d)),
            Ok(d) => {
                last = format!(
                    "The model left out text ({:.0} % kept).",
                    coverage(part, &d.segments) * 100.0
                )
            }
            Err(e) => last = e,
        }
    }
    eprintln!("voxmd: part {index}/{total} falls back to the plain split: {last}");
    Ok(None)
}

/// Stage directions by the configured LLM, part by part. `on_part(k, n)`
/// reports progress. With `cache` set, finished parts are kept there until the
/// whole script is made. A part the model cannot direct is split plainly
/// instead of failing the text (counted in `plain_parts`).
pub async fn llm_script(
    cfg: &AppConfig,
    text: &str,
    cache: Option<&Path>,
    on_part: impl Fn(usize, usize),
) -> Result<VoiceScript, String> {
    let parts = split_parts(text, DIRECT_PART_CHARS);
    let total = parts.len();
    let mut speakers: Vec<Speaker> = Vec::new();
    let mut segments: Vec<Segment> = Vec::new();
    let mut language: Option<String> = None;
    let mut plain_parts = 0usize;
    if let Some(dir) = cache {
        let _ = std::fs::create_dir_all(dir);
    }
    for (i, part) in parts.iter().enumerate() {
        if DIRECT_CANCEL.load(Ordering::SeqCst) {
            return Err("Cancelled.".to_string());
        }
        on_part(i + 1, total);
        let file = cache.map(|d| d.join(format!("{}.json", part_key(cfg, part))));
        let cached: Option<DirectedPart> = file
            .as_ref()
            .and_then(|f| std::fs::read(f).ok())
            .and_then(|b| serde_json::from_slice(&b).ok());
        let directed = match cached {
            Some(d) => Some(d),
            None => {
                let known = serde_json::to_string(&speakers).map_err(|e| e.to_string())?;
                let d = direct_part(cfg, &known, part, i + 1, total).await?;
                if let (Some(d), Some(f)) = (&d, &file) {
                    if let Ok(json) = serde_json::to_vec(d) {
                        let _ = std::fs::write(f, json);
                    }
                }
                d
            }
        };
        let Some(directed) = directed else {
            plain_parts += 1;
            let lang = language.clone().unwrap_or_else(auto);
            segments.extend(plain_part(part, &lang, &mut speakers));
            continue;
        };
        if language.is_none() {
            language = directed.language.filter(|l| !l.trim().is_empty());
        }
        for sp in directed.speakers {
            if !speakers.iter().any(|s| s.id == sp.id) {
                speakers.push(sp);
            }
        }
        segments.extend(
            directed
                .segments
                .into_iter()
                .filter(|s| !s.text.trim().is_empty()),
        );
    }
    // A segment naming a speaker the model forgot to list still gets one.
    for seg in &segments {
        if !speakers.iter().any(|s| s.id == seg.speaker) {
            speakers.push(Speaker {
                id: seg.speaker.clone(),
                name: seg.speaker.clone(),
                description: String::new(),
                voice_id: None,
                voice_name: None,
            });
        }
    }
    if segments.is_empty() {
        return Err("The model returned no segments.".to_string());
    }
    if let Some(dir) = cache {
        let _ = std::fs::remove_dir_all(dir);
    }
    Ok(VoiceScript {
        version: 1,
        language: language.unwrap_or_else(auto),
        speakers,
        segments,
        voice_mode: per_speaker(),
        single_voice_id: None,
        single_voice_name: None,
        provider: String::new(),
        output_file: None,
        made_by: "llm".to_string(),
        plain_parts,
    })
}

/// Pieces of at most `max` characters, cut at sentence ends, then commas,
/// then spaces. Same rule as ReVox's `teile_text`.
pub fn split_for_tts(text: &str, max: usize) -> Vec<String> {
    let mut sentences: Vec<String> = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = text.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        cur.push(c);
        let next_is_space = chars.get(i + 1).is_none_or(|n| n.is_whitespace());
        if matches!(c, '.' | '!' | '?') && next_is_space {
            sentences.push(std::mem::take(&mut cur).trim().to_string());
        }
    }
    if !cur.trim().is_empty() {
        sentences.push(cur.trim().to_string());
    }
    let mut pieces: Vec<String> = Vec::new();
    for mut s in sentences {
        while s.chars().count() > max {
            let head: String = s.chars().take(max).collect();
            let cut = head
                .rfind(", ")
                .map(|i| i + 1)
                .or_else(|| head.rfind(' '))
                .filter(|&i| i > 0)
                .unwrap_or(head.len());
            pieces.push(s[..cut].trim().to_string());
            s = s[cut..].trim().to_string();
        }
        if !s.is_empty() {
            pieces.push(s);
        }
    }
    let mut out: Vec<String> = Vec::new();
    let mut acc = String::new();
    for p in pieces {
        if !acc.is_empty() && acc.chars().count() + p.chars().count() + 1 > max {
            out.push(std::mem::take(&mut acc));
        }
        if !acc.is_empty() {
            acc.push(' ');
        }
        acc.push_str(&p);
    }
    if !acc.is_empty() {
        out.push(acc);
    }
    out
}

/// One request's worth of text with its voice.
#[derive(Debug, Clone, PartialEq)]
struct Piece {
    voice: String,
    text: String,
}

/// Turns the script into requests, plus the pause after each segment. Fails
/// with the speaker's name when a voice is missing.
fn plan(script: &VoiceScript, provider: &Provider) -> Result<Vec<(Vec<Piece>, u32)>, String> {
    let single = script.voice_mode == "single";
    let mut out = Vec::with_capacity(script.segments.len());
    for seg in &script.segments {
        let voice = if single {
            script.single_voice_id.clone()
        } else {
            script
                .speakers
                .iter()
                .find(|s| s.id == seg.speaker)
                .and_then(|s| s.voice_id.clone())
        };
        let voice = voice.filter(|v| !v.trim().is_empty()).ok_or_else(|| {
            if single {
                "Choose a voice first.".to_string()
            } else {
                let name = script
                    .speakers
                    .iter()
                    .find(|s| s.id == seg.speaker)
                    .map(|s| s.name.clone())
                    .unwrap_or_else(|| seg.speaker.clone());
                format!("No voice chosen for {name}.")
            }
        })?;
        let text = seg.text.trim();
        if text.is_empty() {
            continue;
        }
        let pieces = split_for_tts(text, tts::MAX_CHARS_PER_REQUEST)
            .into_iter()
            .map(|t| Piece {
                voice: voice.clone(),
                text: provider.apply_tags(&seg.tags, &t),
            })
            .collect();
        out.push((pieces, seg.pause_after_ms.min(10_000)));
    }
    if out.is_empty() {
        return Err("The script has no text.".to_string());
    }
    Ok(out)
}

/// Where the narration goes; see the module comment for the rule.
pub fn output_path(text_path: &Path, recorded: Option<&str>) -> PathBuf {
    let stem = text_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("narration");
    let plain = text_path.with_file_name(format!("{stem}.mp3"));
    let ours = text_path.with_file_name(format!("{stem} (VoxMD).mp3"));
    let recorded = recorded.map(PathBuf::from);
    if recorded.as_deref() == Some(plain.as_path()) || !plain.exists() {
        plain
    } else {
        ours
    }
}

fn cache_dir(output: &Path) -> PathBuf {
    let stem = output.file_stem().and_then(|s| s.to_str()).unwrap_or("x");
    output.with_file_name(format!(".{stem}.voxmd-parts"))
}

fn cache_key(provider: &Provider, language: &str, piece: &Piece) -> String {
    let mut h = Sha256::new();
    for part in [provider.id().as_str(), language, &piece.voice, &piece.text] {
        h.update(part.as_bytes());
        h.update([0u8]);
    }
    h.finalize()
        .iter()
        .take(16)
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
    stage: &'static str,
    done: usize,
    total: usize,
    message: String,
}

pub fn is_voicing() -> bool {
    VOICING.load(Ordering::SeqCst)
}

pub fn request_cancel() {
    CANCEL.store(true, Ordering::SeqCst);
}

/// Claims the narration slot; `run` gives it back.
pub fn begin() -> Result<(), String> {
    VOICING
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .map_err(|_| "A narration is already running.".to_string())?;
    CANCEL.store(false, Ordering::SeqCst);
    Ok(())
}

struct SlotGuard;
impl Drop for SlotGuard {
    fn drop(&mut self) {
        CANCEL.store(false, Ordering::SeqCst);
        VOICING.store(false, Ordering::SeqCst);
    }
}

pub fn request_cancel_directions() {
    DIRECT_CANCEL.store(true, Ordering::SeqCst);
}

/// Builds the directions, reporting LLM parts as `voice_progress` (stage
/// `analyze`). `text_path` places the resume cache next to the text.
pub async fn build_script(
    app: &AppHandle,
    cfg: &AppConfig,
    text: &str,
    text_path: Option<&Path>,
    use_llm: bool,
) -> Result<VoiceScript, String> {
    DIRECT_CANCEL.store(false, Ordering::SeqCst);
    let lang_hint = if cfg.language.trim().is_empty() {
        "auto".to_string()
    } else {
        cfg.language.trim().to_string()
    };
    if !use_llm {
        return Ok(plain_script(text, &lang_hint));
    }
    let app = app.clone();
    let cache = text_path.map(directions_cache);
    llm_script(cfg, text, cache.as_deref(), move |k, n| {
        let _ = app.emit(
            "voice_progress",
            Progress {
                stage: "analyze",
                done: k.saturating_sub(1),
                total: n,
                message: format!("Directing part {k} of {n}…"),
            },
        );
    })
    .await
}

/// What kind of failure ended a run, so the UI can say what to do about it.
/// The providers' own wording is all there is to go by for the quota cases:
/// ElevenLabs answers 401 for a used-up key, the same status as for a wrong one.
fn failure_reason(error: &str) -> &'static str {
    let e = error.to_lowercase();
    let Some(i) = e.find("http ") else {
        return if e.starts_with("elevenlabs:") || e.starts_with("xai:") {
            "network"
        } else {
            "other"
        };
    };
    let code = &e[i + 5..];
    if e.contains("api key") && e.contains("quota") {
        "keyLimit"
    } else if code.starts_with("402") || e.contains("quota") || e.contains("credits") {
        "quota"
    } else if code.starts_with("401") || code.starts_with("403") {
        "key"
    } else if code.starts_with("429") || code.starts_with("408") || code.starts_with('5') {
        "busy"
    } else {
        "other"
    }
}

/// Every piece in speaking order: its segment, the piece, the pause before it.
fn in_order(planned: &[(Vec<Piece>, u32)]) -> Vec<(usize, &Piece, u32)> {
    let mut jobs = Vec::new();
    let mut pending_pause = LEAD_IN_MS;
    for (si, (pieces, pause)) in planned.iter().enumerate() {
        for piece in pieces {
            jobs.push((si, piece, pending_pause));
            pending_pause = 0;
        }
        pending_pause = *pause;
    }
    jobs
}

/// The finished pieces from the start up to the first missing one, as cache
/// files with the pause before each, and the number of pieces in the script.
/// Later pieces that happen to be done are left out: a file with a hole in the
/// middle would be mistaken for the text.
fn finished_parts(
    cfg: &AppConfig,
    text_path: &Path,
    script: &VoiceScript,
) -> Result<(Vec<(PathBuf, u32)>, usize), String> {
    let provider = Provider::from_config(cfg)?;
    let planned = plan(script, &provider)?;
    let cache = cache_dir(&output_path(text_path, script.output_file.as_deref()));
    let jobs = in_order(&planned);
    let total = jobs.len();
    let done = jobs
        .into_iter()
        .map(|(_, piece, pause)| {
            let key = cache_key(&provider, &script.language, piece);
            (cache.join(format!("{key}.mp3")), pause)
        })
        .take_while(|(f, _)| std::fs::metadata(f).is_ok_and(|m| m.len() > 0))
        .collect();
    Ok((done, total))
}

/// A free name for the partial narration; an existing file is never replaced.
fn partial_path(text_path: &Path) -> PathBuf {
    let stem = text_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("narration");
    let mut n = 1;
    loop {
        let suffix = if n == 1 {
            String::new()
        } else {
            format!(" {n}")
        };
        let p = text_path.with_file_name(format!("{stem} (VoxMD partial{suffix}).mp3"));
        if !p.exists() {
            return p;
        }
        n += 1;
    }
}

/// Joins the finished pieces of an unfinished run into its own MP3. The pieces
/// stay where they are, so the narration can still be completed.
pub fn export_parts(
    cfg: &AppConfig,
    text_path: &Path,
    script: &VoiceScript,
) -> Result<PathBuf, String> {
    let (done, _) = finished_parts(cfg, text_path, script)?;
    if done.is_empty() {
        return Err("No finished parts for these directions.".to_string());
    }
    let out = partial_path(text_path);
    join_parts(&done, &out)?;
    Ok(out)
}

fn join_parts(parts: &[(PathBuf, u32)], output: &Path) -> Result<(), String> {
    let tmp = output.with_extension("mp3.part");
    let write = || -> Result<(), String> {
        let file = std::fs::File::create(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
        let mut out = std::io::BufWriter::new(file);
        let mut format: Option<mp3::FrameInfo> = None;
        for (path, pause) in parts {
            let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
            append_piece(&mut out, &bytes, *pause, &mut format)?;
        }
        out.flush().map_err(|e| e.to_string())
    };
    let result = write().and_then(|()| {
        std::fs::rename(&tmp, output).map_err(|e| format!("{}: {e}", output.display()))
    });
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// The pause, then the audio frames of one piece. `format` is that of the first
/// piece with a readable frame; the silence is made to match it.
fn append_piece(
    out: &mut impl std::io::Write,
    bytes: &[u8],
    pause: u32,
    format: &mut Option<mp3::FrameInfo>,
) -> Result<(), String> {
    let (frames, info) = mp3::audio_frames(bytes);
    if format.is_none() {
        *format = info;
    }
    if let Some(f) = format.as_ref() {
        out.write_all(&mp3::silence(f, pause))
            .map_err(|e| e.to_string())?;
    }
    out.write_all(frames).map_err(|e| e.to_string())
}

/// The narration run. Emits `voice_progress` (stage `speak`, characters done
/// of total) and exactly one `voice_complete`.
pub async fn run(app: AppHandle, cfg: AppConfig, text_path: PathBuf, mut script: VoiceScript) {
    let _slot = SlotGuard;
    let result = run_inner(&app, &cfg, &text_path, &mut script).await;
    let cancelled = CANCEL.load(Ordering::SeqCst);
    let payload = match &result {
        Ok(out) => serde_json::json!({ "outputPath": out.display().to_string() }),
        Err(e) => {
            let (done, total) = finished_parts(&cfg, &text_path, &script)
                .map(|(d, n)| (d.len(), n))
                .unwrap_or_default();
            serde_json::json!({
                "error": e,
                "cancelled": cancelled,
                "reason": failure_reason(e),
                "partsDone": done,
                "partsTotal": total,
                "textPath": text_path.display().to_string(),
            })
        }
    };
    let _ = app.emit("voice_complete", payload);
}

async fn run_inner(
    app: &AppHandle,
    cfg: &AppConfig,
    text_path: &Path,
    script: &mut VoiceScript,
) -> Result<PathBuf, String> {
    let provider = Provider::from_config(cfg)?;
    let planned = plan(script, &provider)?;
    let output = output_path(text_path, script.output_file.as_deref());
    let cache = cache_dir(&output);
    std::fs::create_dir_all(&cache).map_err(|e| format!("{}: {e}", cache.display()))?;
    let http = tts::http_client()?;

    let total: usize = planned
        .iter()
        .flat_map(|(p, _)| p)
        .map(|p| p.text.chars().count())
        .sum();
    let mut done = 0usize;
    let emit = |done: usize, message: String| {
        let _ = app.emit(
            "voice_progress",
            Progress {
                stage: "speak",
                done,
                total,
                message,
            },
        );
    };
    emit(0, "Starting…".to_string());

    // Every piece in order, with the pause that precedes it. Fetched
    // SPEAK_CONCURRENCY at a time, written in order as they arrive, straight
    // to disk: hours of audio never sit in memory as one buffer.
    let n_segments = planned.len();
    let jobs = in_order(&planned);

    let tmp = output.with_extension("mp3.part");
    let result = async {
        let file = std::fs::File::create(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
        let mut out = std::io::BufWriter::new(file);
        let language = script.language.clone();
        let fetches: Vec<_> = jobs
            .iter()
            .map(|(_, piece, _)| {
                let file = cache.join(format!("{}.mp3", cache_key(&provider, &language, piece)));
                fetch_piece(&provider, &http, file, (*piece).clone(), language.clone())
            })
            .collect();
        let mut stream = futures::stream::iter(fetches).buffered(SPEAK_CONCURRENCY);
        let mut format: Option<mp3::FrameInfo> = None;
        for (si, piece, pause) in &jobs {
            if CANCEL.load(Ordering::SeqCst) {
                return Err("Cancelled.".to_string());
            }
            let bytes = stream
                .next()
                .await
                .ok_or_else(|| "Narration stopped early.".to_string())??;
            append_piece(&mut out, &bytes, *pause, &mut format)?;
            done += piece.text.chars().count();
            emit(done, format!("Segment {} of {n_segments}", si + 1));
        }
        out.flush().map_err(|e| e.to_string())?;
        Ok::<(), String>(())
    }
    .await;
    if let Err(e) = result {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    std::fs::rename(&tmp, &output).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("{}: {e}", output.display())
    })?;
    let _ = std::fs::remove_dir_all(&cache);

    // Remember the file, so the next run may overwrite it (and only it).
    script.output_file = Some(output.display().to_string());
    script.provider = cfg.tts_provider.clone();
    let _ = save_script(text_path, script);
    Ok(output)
}

/// A piece from the cache, or spoken and then cached.
async fn fetch_piece(
    provider: &Provider,
    http: &reqwest::Client,
    file: PathBuf,
    piece: Piece,
    language: String,
) -> Result<Vec<u8>, String> {
    if let Ok(b) = std::fs::read(&file) {
        if !b.is_empty() {
            return Ok(b);
        }
    }
    let b = synthesize_with_retry(provider, http, &piece, &language).await?;
    let part = file.with_extension("tmp");
    std::fs::write(&part, &b).map_err(|e| e.to_string())?;
    std::fs::rename(&part, &file).map_err(|e| e.to_string())?;
    Ok(b)
}

/// Whether a failed request is worth another try: rate limits, timeouts,
/// server errors and network trouble are; other client errors (bad key,
/// unknown voice, text rejected) are not.
fn retryable(error: &str) -> bool {
    match error.find("HTTP ") {
        Some(i) => {
            let code = &error[i + 5..];
            code.starts_with("429") || code.starts_with("408") || code.starts_with('5')
        }
        None => true,
    }
}

/// Up to `SPEAK_ATTEMPTS` tries with growing waits (2, 5, 10, 20, 40 s), so a
/// run over several hours survives a dropped connection or a busy provider.
/// The waits notice a cancel within a quarter second.
async fn synthesize_with_retry(
    provider: &Provider,
    http: &reqwest::Client,
    piece: &Piece,
    language: &str,
) -> Result<Vec<u8>, String> {
    const WAITS_S: [u64; 5] = [2, 5, 10, 20, 40];
    let mut attempt = 0;
    loop {
        if CANCEL.load(Ordering::SeqCst) {
            return Err("Cancelled.".to_string());
        }
        match provider
            .synthesize(http, &piece.voice, &piece.text, language)
            .await
        {
            Err(e) if retryable(&e) && attempt + 1 < SPEAK_ATTEMPTS => {
                let wait = WAITS_S[attempt.min(WAITS_S.len() - 1)];
                attempt += 1;
                for _ in 0..wait * 4 {
                    if CANCEL.load(Ordering::SeqCst) {
                        return Err("Cancelled.".to_string());
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                }
            }
            other => return other,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eleven() -> Provider {
        Provider::ElevenLabs {
            key: "k".into(),
            model: "eleven_v4".into(),
        }
    }

    #[test]
    fn transcript_section_is_what_gets_narrated() {
        let md = "# Title\n\n- Source: a.mp3\n\n## Summary\n\nStuff\n\n## Transcript\n\n[00:00:01] **Speaker 1:** Hallo.\n[00:00:04] **Speaker 2:** Hi!\n";
        assert_eq!(
            narration_text(md),
            "**Speaker 1:** Hallo.\n**Speaker 2:** Hi!"
        );
        assert_eq!(narration_text("Just text.\n"), "Just text.");
    }

    #[test]
    fn plain_script_keeps_labelled_speakers() {
        let s = plain_script(
            "**Speaker 1:** Hallo.\n**Speaker 1:** Wie geht's?\n**Speaker 2:** Gut.",
            "de",
        );
        assert_eq!(s.speakers.len(), 2);
        assert_eq!(s.segments.len(), 2);
        assert_eq!(s.segments[0].text, "Hallo. Wie geht's?");
        assert_eq!(s.segments[0].pause_after_ms, 600);
        assert_eq!(s.segments[1].speaker, "S2");
    }

    #[test]
    fn plain_script_reads_prose_with_one_narrator() {
        let s = plain_script(
            "# Kapitel 1\n\nErster Absatz.\nNoch eine Zeile.\n\nZweiter.",
            "de",
        );
        assert_eq!(s.speakers.len(), 1);
        let texts: Vec<_> = s.segments.iter().map(|x| x.text.as_str()).collect();
        assert_eq!(
            texts,
            ["Kapitel 1", "Erster Absatz. Noch eine Zeile.", "Zweiter."]
        );
        assert_eq!(s.segments[0].pause_after_ms, 1000);
    }

    #[test]
    fn model_json_is_found_inside_fences() {
        let answer = "```json\n{\"language\":\"de\",\"speakers\":[{\"id\":\"S1\",\"name\":\"Host\"}],\"segments\":[{\"speaker\":\"S1\",\"text\":\"Hallo.\",\"tags\":[\"calm\"],\"pauseAfterMs\":300}]}\n```";
        let d = parse_directed(answer).unwrap();
        assert_eq!(d.language.as_deref(), Some("de"));
        assert_eq!(d.segments[0].tags, ["calm"]);
        assert!(parse_directed("no json").is_err());
    }

    #[test]
    fn tts_pieces_respect_the_limit_and_sentence_ends() {
        let text = "Erster Satz. Zweiter Satz ist etwas länger. Dritter!";
        let p = split_for_tts(text, 30);
        assert!(p.iter().all(|x| x.chars().count() <= 30), "{p:?}");
        assert_eq!(p.join(" "), text);
        let long = "wort ".repeat(100);
        assert!(split_for_tts(&long, 50)
            .iter()
            .all(|x| x.chars().count() <= 50));
    }

    #[test]
    fn plan_names_the_speaker_without_a_voice() {
        let mut s = plain_script("**Anna:** Hallo.\n**Ben:** Hi.", "de");
        s.speakers[0].voice_id = Some("v1".into());
        assert_eq!(plan(&s, &eleven()).unwrap_err(), "No voice chosen for Ben.");
        s.voice_mode = "single".into();
        s.single_voice_id = Some("v9".into());
        let p = plan(&s, &eleven()).unwrap();
        assert!(p
            .iter()
            .all(|(pieces, _)| pieces.iter().all(|x| x.voice == "v9")));
    }

    #[test]
    fn output_never_replaces_a_foreign_file() {
        let dir = std::env::temp_dir().join(format!("voxmd-voice-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let text = dir.join("Folge.md");
        assert_eq!(output_path(&text, None), dir.join("Folge.mp3"));
        std::fs::write(dir.join("Folge.mp3"), b"original").unwrap();
        assert_eq!(output_path(&text, None), dir.join("Folge (VoxMD).mp3"));
        let ours = dir.join("Folge.mp3").display().to_string();
        assert_eq!(output_path(&text, Some(&ours)), dir.join("Folge.mp3"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn failures_are_told_apart() {
        for (error, reason) in [
            ("ElevenLabs: HTTP 401 This request exceeds your API key (Test) quota of 10000. You have 35 credits remaining, while 84 credits are required for this request.", "keyLimit"),
            ("ElevenLabs: HTTP 401 This request exceeds your quota of 40000. You have 12 credits remaining.", "quota"),
            ("ElevenLabs: HTTP 401 Invalid API key", "key"),
            ("xAI: HTTP 402 Payment required", "quota"),
            ("ElevenLabs: HTTP 429 too_many_concurrent_requests", "busy"),
            ("xAI: HTTP 503 unavailable", "busy"),
            ("ElevenLabs: error sending request for url", "network"),
            ("ElevenLabs: HTTP 400 Unsupported language", "other"),
            ("No voice chosen for Anna.", "other"),
        ] {
            assert_eq!(failure_reason(error), reason, "{error}");
        }
    }

    #[test]
    fn a_partial_file_holds_the_finished_start_and_keeps_the_parts() {
        let dir = std::env::temp_dir().join(format!("voxmd-partial-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let text = dir.join("Folge.md");
        let cfg = AppConfig {
            tts_provider: "elevenlabs".into(),
            elevenlabs_api_key: "test".into(),
            ..Default::default()
        };
        let mut script = plain_script("Eins.", "de");
        script.voice_mode = "single".into();
        script.single_voice_id = Some("v".into());
        script.segments = ["Eins.", "Zwei.", "Drei.", "Vier."]
            .iter()
            .map(|t| seg("S1", t))
            .collect();
        assert!(export_parts(&cfg, &text, &script).is_err());

        // One silent MPEG-1 Layer III frame at 128 kbit/s stands in for speech.
        let mut frame = vec![0xFF, 0xFB, 0x90, 0xC4];
        frame.resize(417, 0);
        let provider = Provider::from_config(&cfg).unwrap();
        let cache = cache_dir(&output_path(&text, None));
        std::fs::create_dir_all(&cache).unwrap();
        let planned = plan(&script, &provider).unwrap();
        // The third piece is missing, the fourth is there.
        for i in [0, 1, 3] {
            let key = cache_key(&provider, "de", &planned[i].0[0]);
            std::fs::write(cache.join(format!("{key}.mp3")), &frame).unwrap();
        }
        let (done, total) = finished_parts(&cfg, &text, &script).unwrap();
        assert_eq!((done.len(), total), (2, 4));
        assert_eq!((done[0].1, done[1].1), (LEAD_IN_MS, 400));

        let first = export_parts(&cfg, &text, &script).unwrap();
        assert_eq!(first, dir.join("Folge (VoxMD partial).mp3"));
        assert!(std::fs::metadata(&first).unwrap().len() > 2 * 417);
        let second = export_parts(&cfg, &text, &script).unwrap();
        assert_eq!(second, dir.join("Folge (VoxMD partial 2).mp3"));
        assert_eq!(std::fs::read_dir(&cache).unwrap().count(), 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn seg(speaker: &str, text: &str) -> Segment {
        Segment {
            speaker: speaker.into(),
            text: text.into(),
            tags: Vec::new(),
            pause_after_ms: 400,
        }
    }

    #[test]
    fn coverage_ignores_labels_and_timestamps_but_catches_dropped_text() {
        let part =
            "[00:00:01] **Anna:** Guten Morgen, wie geht es dir?\n[00:00:04] **Ben:** Gut, danke.";
        let full = [
            seg("A", "Guten Morgen, wie geht es dir?"),
            seg("B", "Gut, danke."),
        ];
        assert!((coverage(part, &full) - 1.0).abs() < 1e-9);
        let short = [seg("A", "Guten Morgen.")];
        assert!(coverage(part, &short) < MIN_COVERAGE);
        assert_eq!(coverage("", &short), 1.0);
    }

    #[test]
    fn only_transient_errors_are_retried() {
        assert!(retryable(
            "ElevenLabs: HTTP 429 too_many_concurrent_requests"
        ));
        assert!(retryable("xAI: HTTP 503 overloaded"));
        assert!(retryable("ElevenLabs: HTTP 408 timeout"));
        assert!(retryable("ElevenLabs: error sending request for url"));
        assert!(!retryable("ElevenLabs: HTTP 401 invalid_api_key"));
        assert!(!retryable("ElevenLabs: HTTP 422 voice not found"));
    }

    #[test]
    fn a_plain_fallback_part_reuses_known_speakers() {
        let mut speakers = vec![Speaker {
            id: "S1".into(),
            name: "Anna".into(),
            description: "Host".into(),
            voice_id: Some("v1".into()),
            voice_name: None,
        }];
        let segs = plain_part("**Anna:** Hallo.\n**Ben:** Hi.", "de", &mut speakers);
        assert_eq!(segs[0].speaker, "S1");
        assert_eq!(speakers.len(), 2);
        assert_eq!(segs[1].speaker, speakers[1].id);
        assert_ne!(speakers[1].id, "S1");
        // Unlabelled prose goes to the first speaker rather than a new narrator.
        let prose = plain_part("Einfach ein Absatz.", "de", &mut speakers);
        assert_eq!(prose[0].speaker, "S1");
        assert_eq!(speakers.len(), 2);
    }

    #[test]
    fn a_long_text_splits_into_parts_within_the_limit() {
        let line = "**Speaker 1:** ".to_string() + &"Ein Satz mit Inhalt. ".repeat(20);
        let text = vec![line; 2000].join("\n");
        let parts = split_parts(&text, DIRECT_PART_CHARS);
        assert!(parts.len() > 50);
        assert!(parts.iter().all(|p| p.len() <= DIRECT_PART_CHARS));
        assert_eq!(parts.join("\n"), text);
    }

    #[test]
    fn cache_key_changes_with_voice_and_text() {
        let p = eleven();
        let a = Piece {
            voice: "v1".into(),
            text: "Hallo".into(),
        };
        let b = Piece {
            voice: "v2".into(),
            text: "Hallo".into(),
        };
        assert_ne!(cache_key(&p, "de", &a), cache_key(&p, "de", &b));
        assert_eq!(cache_key(&p, "de", &a), cache_key(&p, "de", &a.clone()));
    }
}
