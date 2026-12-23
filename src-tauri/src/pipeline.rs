use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

use crate::audio::decode_file_to_mono_16k;
use crate::config::AppConfig;
use crate::diarize;
use crate::llm::{self, make_client};
use crate::meta::{
    self, get_audio_metadata, get_audio_path_for_episode, get_md_path, get_md_path_for_episode,
};
use crate::model_download;
use crate::podcast::{self, QueueItem};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobProgressPayload {
    /// Queue item id (local path or episode URL) — the frontend list key.
    pub path: String,
    pub display_name: String,
    /// queued, download, downloaded, whisper, diarize, transcribed, llm, done,
    /// skipped, error. `downloaded` and `transcribed` mean "waiting for the next
    /// stage", which is busy with another file.
    pub stage: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub whisper_pct: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub download_pct: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overall: Option<OverallProgress>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// Markdown file this row produced (stage `done`) or already had (stage
    /// `skipped` because it exists). A field rather than a substring of
    /// `message`, so the UI does not depend on the wording, and so a skip that
    /// has an output can be told apart from a cancelled one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_path: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverallProgress {
    pub completed: usize,
    pub total: usize,
    pub pct: f32,
}

/// Live work queue plus the flag that closes it.
///
/// Both live under one lock because the download stage's "queue is empty, I am
/// done" decision and `append_to_batch` must not interleave: otherwise an
/// append is acknowledged, the loop exits, and `ProcessingGuard` discards the
/// item that was just accepted.
struct Pending {
    queue: VecDeque<QueueItem>,
    closed: bool,
}

static PROCESSING: AtomicBool = AtomicBool::new(false);
static CANCEL_REQUESTED: AtomicBool = AtomicBool::new(false);
static PENDING: Mutex<Pending> = Mutex::new(Pending {
    queue: VecDeque::new(),
    closed: true,
});
static BATCH_TOTAL: AtomicUsize = AtomicUsize::new(0);
/// Jobs handed on by the download stage but not yet settled.
/// The download stage waits on this so `append_to_batch` still works while the
/// last file is being summarized.
static JOBS_IN_FLIGHT: AtomicUsize = AtomicUsize::new(0);

fn pending_lock() -> std::sync::MutexGuard<'static, Pending> {
    PENDING.lock().unwrap_or_else(|e| e.into_inner())
}

/// Closes the queue and drops whatever is left. Returns the discarded items so
/// a cancel can still report them.
fn close_pending() -> Vec<QueueItem> {
    let mut p = pending_lock();
    p.closed = true;
    p.queue.drain(..).collect()
}

pub fn is_processing() -> bool {
    PROCESSING.load(Ordering::SeqCst)
}

/// Claims the processing slot and clears any stale cancel flag.
///
/// Called synchronously from `start_transcription` *before* it returns, so the
/// frontend can never enable its Cancel button while `PROCESSING` is still false
/// (which used to make `request_cancel` a no-op) and never has its cancel erased
/// by a later reset.
pub fn begin_batch() -> Result<(), String> {
    PROCESSING
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .map_err(|_| "Processing is already running.".to_string())?;
    CANCEL_REQUESTED.store(false, Ordering::SeqCst);
    BATCH_TOTAL.store(0, Ordering::SeqCst);
    JOBS_IN_FLIGHT.store(0, Ordering::SeqCst);
    let mut pending = pending_lock();
    pending.queue.clear();
    pending.closed = false;
    Ok(())
}

/// Gives the processing slot back without running a batch. Only for the caller
/// of [`begin_batch`] that decides not to start after all — `run_batch` uses
/// [`ProcessingGuard`] instead.
pub fn release_batch() {
    let _ = close_pending();
    PROCESSING.store(false, Ordering::SeqCst);
}

/// Releases the processing slot on drop, so no early return (including a panic
/// unwinding out of `run_batch`) can leave the app permanently wedged.
struct ProcessingGuard;

impl Drop for ProcessingGuard {
    fn drop(&mut self) {
        let _ = close_pending();
        BATCH_TOTAL.store(0, Ordering::SeqCst);
        JOBS_IN_FLIGHT.store(0, Ordering::SeqCst);
        CANCEL_REQUESTED.store(false, Ordering::SeqCst);
        PROCESSING.store(false, Ordering::SeqCst);
    }
}

/// Push items onto the live Whisper queue. Safe to call before `run_batch` starts.
pub fn enqueue_items(items: Vec<QueueItem>) -> usize {
    let n = items.len();
    pending_lock().queue.extend(items);
    n
}

pub fn append_to_batch(items: Vec<QueueItem>) -> Result<usize, String> {
    if !is_processing() {
        return Err("No batch is running.".to_string());
    }
    let n = items.len();
    let mut pending = pending_lock();
    if pending.closed {
        return Err("The batch is already finishing.".to_string());
    }
    pending.queue.extend(items);
    Ok(n)
}

fn pop_pending() -> Option<QueueItem> {
    pending_lock().queue.pop_front()
}

fn drain_pending() -> Vec<QueueItem> {
    pending_lock().queue.drain(..).collect()
}

/// Closes the queue iff it is still empty and nothing is in flight, under the
/// same lock `append_to_batch` takes. `true` means the download stage may exit.
fn try_finish_pending() -> bool {
    let mut pending = pending_lock();
    if pending.queue.is_empty() && JOBS_IN_FLIGHT.load(Ordering::SeqCst) == 0 {
        pending.closed = true;
        return true;
    }
    false
}

fn sleep_guard(enabled: bool) -> Option<keepawake::KeepAwake> {
    if !enabled {
        return None;
    }
    match keepawake::Builder::default()
        .reason("VoxMD transcription")
        .app_name("VoxMD")
        .app_reverse_domain("com.fly2nbc.voxmd")
        .idle(true)
        .create()
    {
        Ok(g) => Some(g),
        Err(e) => {
            eprintln!("keepawake: {e}");
            None
        }
    }
}

pub fn request_cancel() {
    CANCEL_REQUESTED.store(true, Ordering::SeqCst);
}

pub(crate) fn cancel_requested() -> bool {
    CANCEL_REQUESTED.load(Ordering::SeqCst)
}

fn emit_job(app: &AppHandle, p: JobProgressPayload) {
    let _ = app.emit("job_progress", &p);
}

fn payload(id: &str, display_name: &str, stage: &str) -> JobProgressPayload {
    JobProgressPayload {
        path: id.to_string(),
        display_name: display_name.to_string(),
        stage: stage.to_string(),
        whisper_pct: None,
        download_pct: None,
        overall: None,
        message: None,
        output_path: None,
    }
}

/// Idle poll interval for the download stage while it waits for more work.
const IDLE_POLL: std::time::Duration = std::time::Duration::from_millis(80);

fn whisper_threads() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get().saturating_sub(1).max(1))
        .unwrap_or(4)
}

type ProgressCb = Box<dyn FnMut(i32)>;
type AbortCb = Box<dyn FnMut() -> bool>;

fn transcribe_samples(
    ctx: &WhisperContext,
    samples: &[f32],
    cfg: &AppConfig,
    on_progress: impl FnMut(i32) + 'static,
) -> Result<Vec<llm::TranscriptLine>, String> {
    let mut state = ctx.create_state().map_err(|e| e.to_string())?;
    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    let lang = cfg.language.trim();
    let lang = if lang.is_empty() { "auto" } else { lang };
    params.set_language(Some(lang));
    params.set_n_threads(whisper_threads() as i32);
    // Inference is by far the longest operation in the app. Without the abort
    // callback a cancel could not take effect until the whole file was done.
    // Both need an explicit turbofish: the `O: Into<Option<F>>` bound leaves `F`
    // ambiguous for the trait solver.
    params
        .set_progress_callback_safe::<Option<ProgressCb>, ProgressCb>(Some(Box::new(on_progress)));
    params.set_abort_callback_safe::<Option<AbortCb>, AbortCb>(Some(Box::new(cancel_requested)));
    state
        .full(params, samples)
        .map_err(|e| format!("Whisper inference: {e}"))?;

    if cancel_requested() {
        return Err("Cancelled.".to_string());
    }

    llm::lines_from_state(&state)
}

/// Queue item with resolved output target and display metadata.
#[derive(Clone, Debug)]
struct WorkItem {
    item: QueueItem,
    md_path: PathBuf,
    /// Local audio file used for Whisper (and optional deletion after success).
    local_audio: PathBuf,
    title: String,
    /// Tag year for local files; podcast items carry the date in `episode`.
    year: Option<String>,
}

fn prepare_work_item(item: &QueueItem) -> Result<WorkItem, String> {
    if item.is_podcast() {
        let Some(ep) = item.episode.clone() else {
            return Err("Podcast entry without episode metadata.".to_string());
        };
        let out_dir = PathBuf::from(ep.output_dir.trim());
        if !out_dir.is_dir() {
            return Err(format!(
                "Podcast output folder not found: {}",
                out_dir.display()
            ));
        }
        // Episodes written before the stem carried the full date keep their old
        // name, so upgrading does not re-transcribe an existing library.
        let legacy = meta::legacy_md_path_for_episode(&out_dir, &ep.title, &ep.date);
        let md_path = if legacy.exists() {
            legacy
        } else {
            get_md_path_for_episode(&out_dir, &ep.title, &ep.date)
        };
        let local_audio = get_audio_path_for_episode(
            &out_dir,
            &ep.title,
            &ep.date,
            &podcast::url_extension(&item.source),
        );
        Ok(WorkItem {
            item: item.clone(),
            md_path,
            local_audio,
            title: ep.title,
            year: None,
        })
    } else {
        let path = PathBuf::from(&item.source);
        let (title, year) = get_audio_metadata(&path);
        // Files transcribed while the name came from the tags keep it.
        let legacy = meta::legacy_md_path(&path, &title, &year);
        let md_path = if legacy.exists() {
            legacy
        } else {
            get_md_path(&path)
        };
        Ok(WorkItem {
            item: item.clone(),
            md_path,
            local_audio: path,
            title,
            year,
        })
    }
}

/// Metadata block under the H1 (toggled by `include_meta`).
fn meta_block(work: &WorkItem) -> String {
    let mut lines = Vec::new();
    if let Some(ep) = &work.item.episode {
        lines.push(format!("- Podcast: {}", ep.feed_title));
        lines.push(format!("- Episode: {}", ep.title));
        if let Some(d) = &ep.date {
            lines.push(format!("- Published: {d}"));
        }
        if let Some(l) = &ep.link {
            lines.push(format!("- Link: {l}"));
        }
    } else {
        let file_name = Path::new(&work.item.source)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("");
        lines.push(format!("- Source: {file_name}"));
        if let Some(y) = &work.year {
            lines.push(format!("- Year: {y}"));
        }
    }
    lines.join("\n")
}

/// Orientation block for the summary prompt.
fn summary_context(work: &WorkItem) -> String {
    if let Some(ep) = &work.item.episode {
        let mut s = format!("Podcast: {}\nEpisode: {}", ep.feed_title, ep.title);
        if let Some(d) = &ep.date {
            s.push_str(&format!("\nPublished: {d}"));
        }
        s
    } else {
        format!("Title: {}", work.title)
    }
}

/// True when writing would produce a file with no summary and no transcript.
fn should_refuse_empty_output(summary: &str, include_transcript: bool) -> bool {
    summary.is_empty() && !include_transcript
}

/// Assembles the Markdown body from the enabled sections.
fn assemble_markdown(
    title: &str,
    meta: Option<&str>,
    summary: &str,
    transcript: Option<&str>,
) -> String {
    let mut content = format!("# {title}\n");
    if let Some(meta) = meta {
        content.push('\n');
        content.push_str(meta);
        content.push('\n');
    }
    if !summary.is_empty() {
        content.push('\n');
        content.push_str(summary);
        content.push('\n');
    }
    if let Some(transcript) = transcript {
        content.push_str("\n## Transcript\n\n");
        content.push_str(transcript);
        content.push('\n');
    }
    content
}

/// One job between "picked off the queue" and "settled". Counted in
/// `JOBS_IN_FLIGHT` from the moment the download stage hands it on until the
/// value is dropped — whichever stage settles it (error, cancel, written file).
/// The download stage may only finish while this count is zero, so an
/// `append_to_batch` during the last summary is never lost.
struct InFlight;

impl InFlight {
    fn new() -> Self {
        JOBS_IN_FLIGHT.fetch_add(1, Ordering::SeqCst);
        InFlight
    }
}

impl Drop for InFlight {
    fn drop(&mut self) {
        JOBS_IN_FLIGHT.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Download stage → Whisper stage: the audio is on disk.
struct ReadyJob {
    work: WorkItem,
    audio_path: PathBuf,
    _inflight: InFlight,
}

/// Whisper stage → summary stage: the transcript is done.
pub struct TranscribedJob {
    work: WorkItem,
    raw_text: String,
    _inflight: InFlight,
}

async fn llm_stage(
    app: AppHandle,
    cfg: AppConfig,
    job: TranscribedJob,
    done_counter: Arc<AtomicUsize>,
) {
    let id = job.work.item.id.clone();
    let display_name = job.work.item.display_name.clone();

    // Counts as settled like `emit_error` does, so the overall bar still reaches
    // its total after a cancel instead of freezing part-way.
    let emit_cancel = |app: &AppHandle| {
        let c = done_counter.fetch_add(1, Ordering::SeqCst) + 1;
        let mut p = payload(&id, &display_name, "skipped");
        p.overall = Some(progress(c, BATCH_TOTAL.load(Ordering::SeqCst)));
        p.message = Some("Cancelled.".to_string());
        emit_job(app, p);
    };

    if cancel_requested() {
        emit_cancel(&app);
        return;
    }

    let transcript = job.raw_text;

    // Skipped silently when no API key is configured (see AppConfig::summary_enabled).
    let summary = if cfg.summary_enabled() {
        let mut p = payload(&id, &display_name, "llm");
        p.message = Some("Summary…".to_string());
        emit_job(&app, p);

        let client = make_client(&cfg);
        let context = summary_context(&job.work);
        let app_cb = app.clone();
        let id_cb = id.clone();
        let name_cb = display_name.clone();
        let result = tokio::select! {
            _ = wait_until_cancelled() => {
                emit_cancel(&app);
                return;
            }
            result = llm::generate_summary(&client, &cfg, &context, &transcript, move |part, total| {
                let mut p = payload(&id_cb, &name_cb, "llm");
                p.message = Some(if part == 0 {
                    format!("Summary… (combining {total} parts)")
                } else if total <= 1 {
                    "Summary…".to_string()
                } else {
                    format!("Summary… (part {part}/{total})")
                });
                emit_job(&app_cb, p);
            }) => result,
        };
        match result {
            Ok(s) => s.trim().to_string(),
            Err(e) => {
                emit_error(
                    &app,
                    &id,
                    &display_name,
                    format!("Summary: {e}"),
                    &done_counter,
                );
                return;
            }
        }
    } else {
        String::new()
    };

    // Refuse to write a file that would carry no content. Without this an empty
    // completion plus `include_transcript = false` produced a bare "# Title" —
    // and the source audio was then deleted below.
    if should_refuse_empty_output(&summary, cfg.include_transcript) {
        emit_error(
            &app,
            &id,
            &display_name,
            "Summary was empty and the transcript is disabled — nothing to write. \
             Source file kept."
                .to_string(),
            &done_counter,
        );
        return;
    }

    if cancel_requested() {
        emit_cancel(&app);
        return;
    }

    let meta = if cfg.include_meta {
        Some(meta_block(&job.work))
    } else {
        None
    };
    let transcript_section = if cfg.include_transcript {
        Some(transcript.as_str())
    } else {
        None
    };
    let content = assemble_markdown(
        &job.work.title,
        meta.as_deref(),
        &summary,
        transcript_section,
    );

    let md_path = &job.work.md_path;
    // Blocking write on an async task: transcripts reach a few MB, so hand it to
    // the blocking pool rather than stalling a runtime worker.
    let write_res = {
        let md_path = md_path.clone();
        tokio::task::spawn_blocking(move || std::fs::write(md_path, content))
            .await
            .map_err(|e| e.to_string())
            .and_then(|r| r.map_err(|e| e.to_string()))
    };
    if let Err(e) = write_res {
        emit_error(
            &app,
            &id,
            &display_name,
            format!("Save failed: {e}"),
            &done_counter,
        );
        return;
    }

    // Optional: delete audio only. Markdown was just written and is never removed.
    let deletion_note = if cfg.delete_source_after_success {
        let audio = &job.work.local_audio;
        if audio == md_path {
            String::new()
        } else {
            match std::fs::remove_file(audio) {
                Ok(()) => String::new(),
                Err(e) => format!(" (audio deletion failed: {e})"),
            }
        }
    } else {
        String::new()
    };

    let c = done_counter.fetch_add(1, Ordering::SeqCst) + 1;
    let mut p = payload(&id, &display_name, "done");
    p.overall = Some(progress(c, BATCH_TOTAL.load(Ordering::SeqCst)));
    p.message = Some(format!("Saved: {}{}", md_path.display(), deletion_note));
    p.output_path = Some(md_path.display().to_string());
    emit_job(&app, p);
}

fn progress(completed: usize, total: usize) -> OverallProgress {
    OverallProgress {
        completed,
        total,
        pct: if total > 0 {
            (completed as f32 / total as f32) * 100.0
        } else {
            100.0
        },
    }
}

fn overall_snapshot(done: &Arc<AtomicUsize>) -> OverallProgress {
    progress(
        done.load(Ordering::SeqCst),
        BATCH_TOTAL.load(Ordering::SeqCst),
    )
}

/// Terminal failure for one item. Counts it as settled so the overall bar still
/// reaches 100% when some items fail — previously only the success path counted.
fn emit_error(
    app: &AppHandle,
    id: &str,
    display_name: &str,
    message: String,
    done: &Arc<AtomicUsize>,
) {
    let c = done.fetch_add(1, Ordering::SeqCst) + 1;
    let mut p = payload(id, display_name, "error");
    p.overall = Some(progress(c, BATCH_TOTAL.load(Ordering::SeqCst)));
    p.message = Some(message);
    emit_job(app, p);
}

fn emit_skipped_remaining(app: &AppHandle, done: &Arc<AtomicUsize>) {
    for item in drain_pending() {
        let mut p = payload(&item.id, &item.display_name, "skipped");
        p.overall = Some(overall_snapshot(done));
        p.message = Some("Cancelled.".to_string());
        emit_job(app, p);
    }
}

fn emit_cancelled(app: &AppHandle, id: &str, display_name: &str, done: &Arc<AtomicUsize>) {
    let mut p = payload(id, display_name, "skipped");
    p.message = Some("Cancelled.".to_string());
    emit_job(app, p);
    emit_skipped_remaining(app, done);
}

async fn wait_until_cancelled() {
    while !cancel_requested() {
        tokio::time::sleep(std::time::Duration::from_millis(40)).await;
    }
}

/// Pipeline: download (file N+2), Whisper (file N+1) and LLM (file N) run in
/// parallel, but never more than one of each. Channels of capacity 1 bound
/// how far a stage can run ahead.
///
/// The caller must already hold the processing slot via [`begin_batch`].
/// Exactly one `batch_complete` is emitted on every exit path — the frontend
/// clears its `processing` flag there and would otherwise hang forever.
pub async fn run_batch(app: AppHandle, cfg: AppConfig) {
    let _guard = ProcessingGuard;
    let _awake = sleep_guard(cfg.prevent_sleep);

    let (total, result) = run_batch_inner(&app, cfg).await;
    let cancelled = cancel_requested();

    let mut done = serde_json::json!({ "total": total, "cancelled": cancelled });
    if let Err(e) = &result {
        done["error"] = serde_json::Value::String(e.clone());
    }
    let _ = app.emit("batch_complete", &done);
}

/// Returns the number of items that entered the pipeline plus the batch outcome.
async fn run_batch_inner(app: &AppHandle, cfg: AppConfig) -> (usize, Result<(), String>) {
    if let Err(e) = cfg.validate_for_run() {
        return (0, Err(e));
    }

    // A cloud engine labels speakers itself and needs no local model at all.
    let cloud = if cfg.cloud_transcription() {
        match crate::cloud_stt::Engine::from_config(&cfg) {
            Ok(e) => Some(e),
            Err(e) => return (0, Err(e)),
        }
    } else {
        None
    };

    if cfg.diarization_enabled && cloud.is_none() {
        let mut p = payload("", "", "queued");
        p.message = Some("Preparing speaker models…".to_string());
        emit_job(app, p);
        // ~55 MB across three files (two ONNX models plus the ONNX Runtime
        // library); without progress the app looks frozen on the first diarized
        // run. Throttled to whole percent like the Whisper model.
        let app_dl = app.clone();
        let last_pct = AtomicI32::new(-1);
        let res = diarize::ensure_models(move |step, of, dl, total| {
            let pct = (dl * 100).checked_div(total).unwrap_or(0) as i32;
            if last_pct.swap(pct, Ordering::Relaxed) == pct {
                return;
            }
            let _ = app_dl.emit(
                "model_download_progress",
                serde_json::json!({
                    "stage": "downloading",
                    "model": format!("speaker models ({step}/{of})"),
                    "downloaded": dl,
                    "total": total,
                    "pct": pct,
                }),
            );
        })
        .await;
        let _ = app.emit(
            "model_download_progress",
            serde_json::json!({ "stage": "ready" }),
        );
        if let Err(e) = res {
            return (0, Err(e));
        }
    }

    // Resolve Whisper model (download from HuggingFace if name given and not cached).
    let model_path = if cloud.is_some() {
        None
    } else {
        let app_dl = app.clone();
        let model_name = cfg.whisper_model.clone();
        let _ = app_dl.emit(
            "model_download_progress",
            serde_json::json!({ "stage": "resolving", "model": model_name }),
        );
        // Throttled to whole percent: the raw callback fires per chunk, which for a
        // 3 GB model would flood the webview with hundreds of thousands of events.
        let last_pct = AtomicI32::new(-1);
        match model_download::resolve_model(&model_name.clone(), move |dl, total| {
            let pct = (dl * 100).checked_div(total).unwrap_or(0) as i32;
            if last_pct.swap(pct, Ordering::Relaxed) == pct {
                return;
            }
            let _ = app_dl.emit(
                "model_download_progress",
                serde_json::json!({
                    "stage": "downloading",
                    "model": model_name,
                    "downloaded": dl,
                    "total": total,
                    "pct": pct,
                }),
            );
        })
        .await
        {
            Ok(p) => Some(p),
            Err(e) => return (0, Err(e)),
        }
    };
    if let Some(path) = &model_path {
        let _ = app.emit(
            "model_download_progress",
            serde_json::json!({ "stage": "ready", "path": path.display().to_string() }),
        );
    }

    let done_counter = Arc::new(AtomicUsize::new(0));

    // Three stages, each working on exactly one file at a time and each taking
    // the next job as soon as it is free: download (N+2) → Whisper (N+1) →
    // summary (N). Channels of capacity 1 bound how far one stage can run ahead.
    let (ready_tx, ready_rx) = tokio::sync::mpsc::channel::<ReadyJob>(1);
    let (done_tx, mut done_rx) = tokio::sync::mpsc::channel::<TranscribedJob>(1);

    let app_d = app.clone();
    let done_d = done_counter.clone();
    let download_task =
        tokio::task::spawn_blocking(move || download_stage(&app_d, ready_tx, &done_d));

    let app_w = app.clone();
    let cfg_w = cfg.clone();
    let done_w = done_counter.clone();
    let whisper_task = tokio::task::spawn_blocking(move || {
        let engine = match (&model_path, cloud) {
            (_, Some(c)) => Engine::Cloud(c),
            (Some(p), None) => Engine::Local(p.as_path()),
            (None, None) => unreachable!("a local run always resolves a model"),
        };
        whisper_stage(&app_w, &cfg_w, engine, ready_rx, done_tx, &done_w)
    });

    let app_l = app.clone();
    let cfg_l = cfg;
    let done_llm = done_counter.clone();
    let llm_task = tokio::spawn(async move {
        while let Some(job) = done_rx.recv().await {
            llm_stage(app_l.clone(), cfg_l.clone(), job, done_llm.clone()).await;
        }
    });

    // Always await every stage, including on the error paths below: detaching
    // one let `job_progress` events arrive after `batch_complete` and revive rows
    // the frontend had already settled. Each stage ends once its input closes.
    let dl_res = download_task.await;
    let wh_res = whisper_task.await;
    let _ = llm_task.await;
    let total = BATCH_TOTAL.load(Ordering::SeqCst);

    match (dl_res, wh_res) {
        // Panic inside a blocking task. This used to bail out with `?`, leaving
        // PROCESSING set forever; the guard in `run_batch` now covers it regardless.
        (Err(e), _) => (total, Err(format!("Download task failed: {e}"))),
        (_, Err(e)) => (total, Err(format!("Transcription task failed: {e}"))),
        (_, Ok(Err(e))) => (total, Err(e)),
        _ => (total, Ok(())),
    }
}

/// Reports one job that a cancel caught between stages.
fn emit_cancelled_job(app: &AppHandle, work: &WorkItem) {
    let mut p = payload(&work.item.id, &work.item.display_name, "skipped");
    p.message = Some("Cancelled.".to_string());
    emit_job(app, p);
}

/// Stage 1: owns the live queue. Resolves each item, skips existing output,
/// downloads podcast episodes, and hands the audio path to Whisper.
///
/// The only stage that may close the queue (`try_finish_pending`), and only
/// once nothing is in flight downstream.
fn download_stage(
    app: &AppHandle,
    tx: tokio::sync::mpsc::Sender<ReadyJob>,
    done: &Arc<AtomicUsize>,
) {
    loop {
        if cancel_requested() {
            emit_skipped_remaining(app, done);
            break;
        }

        let Some(item) = pop_pending() else {
            // Stay alive while a later stage still has a job, so files added via
            // `append_to_batch` are not dropped. The recheck after the sleep runs
            // under the queue lock, so an acknowledged append is never lost.
            std::thread::sleep(IDLE_POLL);
            if !cancel_requested() && try_finish_pending() {
                break;
            }
            continue;
        };

        let wi = match prepare_work_item(&item) {
            Ok(w) => w,
            Err(e) => {
                let mut p = payload(&item.id, &item.display_name, "error");
                p.message = Some(e);
                emit_job(app, p);
                continue;
            }
        };
        if wi.md_path.exists() {
            let mut p = payload(&wi.item.id, &wi.item.display_name, "skipped");
            p.message = Some(format!("Skipped (exists): {}", wi.md_path.display()));
            p.output_path = Some(wi.md_path.display().to_string());
            emit_job(app, p);
            continue;
        }

        BATCH_TOTAL.fetch_add(1, Ordering::SeqCst);
        let id = wi.item.id.clone();
        let display_name = wi.item.display_name.clone();

        // Podcast episodes: download into the chosen output folder (same stem as the .md).
        let audio_path = if wi.item.is_podcast() && !wi.local_audio.exists() {
            let mut p = payload(&id, &display_name, "download");
            p.download_pct = Some(0);
            p.overall = Some(overall_snapshot(done));
            emit_job(app, p);

            let app_p = app.clone();
            let id_p = id.clone();
            let disp_p = display_name.clone();
            let last_pct = AtomicI32::new(-1);
            let dest = wi.local_audio.clone();
            let dl =
                podcast::download_to_file_blocking(&wi.item.source, &dest, move |dl, total_b| {
                    // No Content-Length means no meaningful percentage.
                    let Some(pct) = (dl * 100).checked_div(total_b) else {
                        return;
                    };
                    let pct = pct as i32;
                    if last_pct.swap(pct, Ordering::Relaxed) == pct {
                        return;
                    }
                    let mut p = payload(&id_p, &disp_p, "download");
                    p.download_pct = Some(pct);
                    emit_job(&app_p, p);
                });
            match dl {
                Ok(()) => dest,
                Err(e) => {
                    // A cancel mid-download surfaces here; report the whole
                    // remaining tail as cancelled rather than as one error.
                    if cancel_requested() {
                        emit_cancelled(app, &id, &display_name, done);
                        break;
                    }
                    emit_error(app, &id, &display_name, e, done);
                    continue;
                }
            }
        } else {
            wi.local_audio.clone()
        };

        // Waiting for Whisper: the row reads "queued" again rather than keeping
        // a finished download bar. Local files skip this — nothing changed.
        if wi.item.is_podcast() {
            emit_job(app, payload(&id, &display_name, "downloaded"));
        }

        let mut job = ReadyJob {
            work: wi,
            audio_path,
            _inflight: InFlight::new(),
        };
        let mut handed_on = false;
        loop {
            if cancel_requested() {
                emit_cancelled(app, &id, &display_name, done);
                break;
            }
            match tx.try_send(job) {
                Ok(()) => {
                    handed_on = true;
                    break;
                }
                Err(tokio::sync::mpsc::error::TrySendError::Full(back)) => {
                    job = back;
                    std::thread::sleep(std::time::Duration::from_millis(40));
                }
                // Whisper is gone (its model failed to load); its error ends the batch.
                Err(tokio::sync::mpsc::error::TrySendError::Closed(_)) => break,
            }
        }
        if !handed_on {
            break;
        }
    }
    // Dropping `tx` ends the Whisper stage once it has drained the channel.
}

/// Stage 2: owns the single `WhisperContext`. Decodes, transcribes, optionally
/// diarizes, and hands the transcript to the summary stage.
/// What the transcription stage runs on.
enum Engine<'a> {
    Local(&'a Path),
    Cloud(crate::cloud_stt::Engine),
}

/// One cloud upload, polled for a cancel every 250 ms: the request itself is
/// dropped on cancel, which is the hard cancel local Whisper cannot offer.
fn transcribe_in_cloud(
    engine: &crate::cloud_stt::Engine,
    cfg: &AppConfig,
    audio_path: &Path,
) -> Result<(Vec<llm::TranscriptLine>, Vec<Option<usize>>), String> {
    tokio::runtime::Handle::current().block_on(async {
        let work = crate::cloud_stt::transcribe(engine, cfg, audio_path);
        tokio::pin!(work);
        loop {
            tokio::select! {
                res = &mut work => return res,
                _ = tokio::time::sleep(std::time::Duration::from_millis(250)) => {
                    if cancel_requested() {
                        return Err("Cancelled.".to_string());
                    }
                }
            }
        }
    })
}

fn whisper_stage(
    app: &AppHandle,
    cfg: &AppConfig,
    engine: Engine<'_>,
    mut rx: tokio::sync::mpsc::Receiver<ReadyJob>,
    tx: tokio::sync::mpsc::Sender<TranscribedJob>,
    done: &Arc<AtomicUsize>,
) -> Result<(), String> {
    let model_path = match engine {
        Engine::Cloud(cloud) => return cloud_stage(app, cfg, &cloud, rx, tx, done),
        Engine::Local(p) => p,
    };
    let want_gpu = cfg.use_gpu;
    let gpu_ok = crate::vulkan_runtime::gpu_usable();
    if want_gpu && !gpu_ok {
        // Settings badge only shows this when the drawer is open; surface it
        // once at batch start so a "Use GPU" run is not silently on CPU.
        let mut p = payload("", "", "queued");
        p.message = Some(
            "GPU requested but Vulkan loader unavailable — running Whisper on CPU.".to_string(),
        );
        emit_job(app, p);
    }
    let ctx_params = WhisperContextParameters {
        use_gpu: gpu_ok && want_gpu,
        ..Default::default()
    };

    let model_path_str = model_path
        .to_str()
        .ok_or_else(|| "Whisper model path contains non-UTF-8 characters".to_string())?;
    let ctx = WhisperContext::new_with_params(model_path_str, ctx_params)
        .map_err(|e| format!("Whisper init: {e}"))?;

    // Drains the channel even after a cancel, so every job that reached it is
    // reported; the download stage stops feeding it and closes it.
    while let Some(job) = rx.blocking_recv() {
        let ReadyJob {
            work: wi,
            audio_path,
            _inflight,
        } = job;
        let id = wi.item.id.clone();
        let display_name = wi.item.display_name.clone();

        if cancel_requested() {
            emit_cancelled_job(app, &wi);
            continue;
        }

        let mut p = payload(&id, &display_name, "whisper");
        p.whisper_pct = Some(0);
        p.overall = Some(overall_snapshot(done));
        emit_job(app, p);

        // Whisper reports whole percent; dedupe so one event per percent reaches the UI.
        let on_progress = {
            let app_pg = app.clone();
            let id_pg = id.clone();
            let disp_pg = display_name.clone();
            let mut last = 0i32;
            move |pct: i32| {
                if pct == last {
                    return;
                }
                last = pct;
                let mut p = payload(&id_pg, &disp_pg, "whisper");
                p.whisper_pct = Some(pct);
                emit_job(&app_pg, p);
            }
        };

        let samples = match decode_file_to_mono_16k(&audio_path, cancel_requested) {
            Ok(s) => s,
            Err(e) => {
                if cancel_requested() || e == "Cancelled." {
                    emit_cancelled_job(app, &wi);
                } else {
                    emit_error(app, &id, &display_name, e, done);
                }
                continue;
            }
        };

        let lines = match transcribe_samples(&ctx, &samples, cfg, on_progress) {
            Ok(t) => t,
            Err(e) => {
                if cancel_requested() || e == "Cancelled." {
                    emit_cancelled_job(app, &wi);
                } else {
                    emit_error(app, &id, &display_name, e, done);
                }
                continue;
            }
        };

        if lines.is_empty() {
            emit_error(
                app,
                &id,
                &display_name,
                "No speech detected.".to_string(),
                done,
            );
            continue;
        }

        let mut raw = llm::format_transcript(&lines, &[]);
        if cfg.diarization_enabled {
            let mut p = payload(&id, &display_name, "diarize");
            p.message = Some("Separating speakers…".to_string());
            emit_job(app, p);
            match diarize::label_transcript(&samples, &lines, cfg.speaker_count(), cancel_requested)
            {
                Ok(labeled) => raw = labeled,
                Err(e) if cancel_requested() || e == "Cancelled." => {
                    emit_cancelled_job(app, &wi);
                    continue;
                }
                Err(e) => {
                    // Keep the unlabeled transcript rather than failing the file.
                    let mut p = payload(&id, &display_name, "diarize");
                    p.message = Some(format!("Speaker labels skipped: {e}"));
                    emit_job(app, p);
                }
            }
        }
        drop(samples);

        if cancel_requested() {
            emit_cancelled_job(app, &wi);
            continue;
        }

        // Waiting for the summary stage: say so instead of leaving a 100 % bar.
        emit_job(app, payload(&id, &display_name, "transcribed"));

        let job = TranscribedJob {
            work: wi,
            raw_text: raw,
            _inflight,
        };
        // The summary stage keeps receiving until this sender is dropped, and on
        // a cancel it settles each job at once, so this cannot block for long.
        if tx.blocking_send(job).is_err() {
            break;
        }
    }
    Ok(())
}

/// The transcription stage with a cloud engine: same contract as the Whisper
/// loop (one file at a time, drains its input on cancel, one terminal event
/// per job), but each file is one upload and no model is loaded.
fn cloud_stage(
    app: &AppHandle,
    cfg: &AppConfig,
    engine: &crate::cloud_stt::Engine,
    mut rx: tokio::sync::mpsc::Receiver<ReadyJob>,
    tx: tokio::sync::mpsc::Sender<TranscribedJob>,
    done: &Arc<AtomicUsize>,
) -> Result<(), String> {
    while let Some(job) = rx.blocking_recv() {
        let ReadyJob {
            work: wi,
            audio_path,
            _inflight,
        } = job;
        let id = wi.item.id.clone();
        let display_name = wi.item.display_name.clone();

        if cancel_requested() {
            emit_cancelled_job(app, &wi);
            continue;
        }

        // No percentage: the provider reports none, so the card shows an
        // indeterminate bar instead of a fabricated one.
        let mut p = payload(&id, &display_name, "whisper");
        p.message = Some(format!("Transcribing with {}…", engine.label()));
        p.overall = Some(overall_snapshot(done));
        emit_job(app, p);

        let (lines, speakers) = match transcribe_in_cloud(engine, cfg, &audio_path) {
            Ok(t) => t,
            Err(e) => {
                if cancel_requested() || e == "Cancelled." {
                    emit_cancelled_job(app, &wi);
                } else {
                    emit_error(app, &id, &display_name, e, done);
                }
                continue;
            }
        };
        if lines.is_empty() {
            emit_error(
                app,
                &id,
                &display_name,
                "No speech detected.".to_string(),
                done,
            );
            continue;
        }
        let raw = llm::format_transcript(&lines, &speakers);

        emit_job(app, payload(&id, &display_name, "transcribed"));
        let job = TranscribedJob {
            work: wi,
            raw_text: raw,
            _inflight,
        };
        if tx.blocking_send(job).is_err() {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::podcast::EpisodeMeta;
    use std::sync::Mutex;

    /// Guards that touch the process-wide PROCESSING / CANCEL atomics.
    static GUARD_LOCK: Mutex<()> = Mutex::new(());

    fn local_work(title: &str, source: &str) -> WorkItem {
        WorkItem {
            item: QueueItem {
                id: source.to_string(),
                kind: "local".to_string(),
                source: source.to_string(),
                display_name: title.to_string(),
                episode: None,
            },
            md_path: PathBuf::from("/tmp/out.md"),
            local_audio: PathBuf::from(source),
            title: title.to_string(),
            year: Some("2024".to_string()),
        }
    }

    fn podcast_work(title: &str, feed: &str, date: Option<&str>) -> WorkItem {
        let ep = EpisodeMeta {
            feed_title: feed.to_string(),
            title: title.to_string(),
            date: date.map(str::to_string),
            link: Some("https://example.com/ep".to_string()),
            output_dir: "/tmp/out".to_string(),
        };
        WorkItem {
            item: QueueItem {
                id: "https://example.com/a.mp3".to_string(),
                kind: "podcast".to_string(),
                source: "https://example.com/a.mp3".to_string(),
                display_name: title.to_string(),
                episode: Some(ep),
            },
            md_path: PathBuf::from("/tmp/out/ep.md"),
            local_audio: PathBuf::from("/tmp/out/ep.mp3"),
            title: title.to_string(),
            year: None,
        }
    }

    #[test]
    fn assemble_markdown_respects_section_toggles() {
        let full = assemble_markdown(
            "Talk",
            Some("- Source: a.mp3"),
            "## Summary\nHi",
            Some("[00:00:00] hello"),
        );
        assert!(full.starts_with("# Talk\n"));
        assert!(full.contains("- Source: a.mp3"));
        assert!(full.contains("## Summary\nHi"));
        assert!(full.contains("## Transcript\n\n[00:00:00] hello\n"));

        let summary_only = assemble_markdown("Talk", None, "## Summary\nHi", None);
        assert!(!summary_only.contains("Transcript"));
        assert!(!summary_only.contains("Source"));
    }

    #[test]
    fn refuse_empty_output_guard() {
        assert!(should_refuse_empty_output("", false));
        assert!(!should_refuse_empty_output("", true));
        assert!(!should_refuse_empty_output("## Summary", false));
    }

    #[test]
    fn meta_and_summary_context_for_local_and_podcast() {
        let local = local_work("Title", "/audio/file.mp3");
        let meta = meta_block(&local);
        assert!(meta.contains("Source: file.mp3"));
        assert!(meta.contains("Year: 2024"));
        assert_eq!(summary_context(&local), "Title: Title");

        let pod = podcast_work("Ep One", "Feed", Some("2024-06-01"));
        let meta = meta_block(&pod);
        assert!(meta.contains("Podcast: Feed"));
        assert!(meta.contains("Episode: Ep One"));
        assert!(meta.contains("Published: 2024-06-01"));
        assert!(meta.contains("Link: https://example.com/ep"));
        let ctx = summary_context(&pod);
        assert!(ctx.contains("Podcast: Feed"));
        assert!(ctx.contains("Published: 2024-06-01"));
    }

    #[test]
    fn progress_handles_zero_total() {
        let p = progress(0, 0);
        assert_eq!(p.pct, 100.0);
        let p = progress(1, 4);
        assert_eq!(p.pct, 25.0);
    }

    #[test]
    fn prepare_work_item_rejects_podcast_without_episode() {
        let item = QueueItem {
            id: "x".into(),
            kind: "podcast".into(),
            source: "https://example.com/a.mp3".into(),
            display_name: "x".into(),
            episode: None,
        };
        let err = prepare_work_item(&item).unwrap_err();
        assert!(err.contains("without episode"));
    }

    #[test]
    fn prepare_work_item_rejects_missing_output_dir() {
        let item = QueueItem {
            id: "x".into(),
            kind: "podcast".into(),
            source: "https://example.com/a.mp3".into(),
            display_name: "x".into(),
            episode: Some(EpisodeMeta {
                feed_title: "F".into(),
                title: "T".into(),
                date: Some("2024-01-02".into()),
                link: None,
                output_dir: "/nonexistent/voxmd-test-dir-xyz".into(),
            }),
        };
        let err = prepare_work_item(&item).unwrap_err();
        assert!(err.contains("not found"));
    }

    #[test]
    fn prepare_work_item_prefers_legacy_md_path() {
        let dir = std::env::temp_dir().join(format!("voxmd-pipeline-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let legacy =
            meta::legacy_md_path_for_episode(&dir, "Daily Show", &Some("2024-03-15".into()));
        std::fs::write(&legacy, "# old\n").unwrap();

        let item = QueueItem {
            id: "https://example.com/a.mp3".into(),
            kind: "podcast".into(),
            source: "https://example.com/a.mp3".into(),
            display_name: "Daily Show".into(),
            episode: Some(EpisodeMeta {
                feed_title: "Feed".into(),
                title: "Daily Show".into(),
                date: Some("2024-03-15".into()),
                link: None,
                output_dir: dir.to_string_lossy().into_owned(),
            }),
        };
        let wi = prepare_work_item(&item).unwrap();
        assert_eq!(wi.md_path, legacy);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn prepare_work_item_local_file() {
        let dir = std::env::temp_dir().join(format!("voxmd-local-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let audio = dir.join("clip.wav");
        std::fs::write(&audio, b"not really wav").unwrap();

        let item = QueueItem {
            id: audio.to_string_lossy().into_owned(),
            kind: "local".into(),
            source: audio.to_string_lossy().into_owned(),
            display_name: "clip.wav".into(),
            episode: None,
        };
        let wi = prepare_work_item(&item).unwrap();
        assert_eq!(wi.local_audio, audio);
        assert_eq!(wi.md_path, dir.join("clip.md"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn processing_guard_releases_slot_on_drop() {
        let _lock = GUARD_LOCK.lock().unwrap();
        // Clear any leftover from a panicked prior run.
        PROCESSING.store(false, Ordering::SeqCst);
        CANCEL_REQUESTED.store(false, Ordering::SeqCst);

        begin_batch().unwrap();
        assert!(is_processing());
        {
            let _g = ProcessingGuard;
        }
        assert!(!is_processing());
        begin_batch().unwrap();
        let _g = ProcessingGuard;
    }

    #[test]
    fn append_to_batch_requires_a_running_slot() {
        let _lock = GUARD_LOCK.lock().unwrap();
        PROCESSING.store(false, Ordering::SeqCst);
        CANCEL_REQUESTED.store(false, Ordering::SeqCst);
        pending_lock().queue.clear();

        let item = QueueItem {
            id: "/tmp/a.mp3".into(),
            kind: "local".into(),
            source: "/tmp/a.mp3".into(),
            display_name: "a.mp3".into(),
            episode: None,
        };
        assert!(append_to_batch(vec![item.clone()]).is_err());
        begin_batch().unwrap();
        let _g = ProcessingGuard;
        assert_eq!(append_to_batch(vec![item]).unwrap(), 1);
        assert_eq!(pending_lock().queue.len(), 1);
    }

    #[test]
    fn finishing_the_queue_rejects_further_appends() {
        let _lock = GUARD_LOCK.lock().unwrap();
        PROCESSING.store(false, Ordering::SeqCst);
        CANCEL_REQUESTED.store(false, Ordering::SeqCst);
        JOBS_IN_FLIGHT.store(0, Ordering::SeqCst);

        let item = QueueItem {
            id: "/tmp/a.mp3".into(),
            kind: "local".into(),
            source: "/tmp/a.mp3".into(),
            display_name: "a.mp3".into(),
            episode: None,
        };

        begin_batch().unwrap();
        let _g = ProcessingGuard;
        // A job still in flight keeps the queue open for late arrivals.
        JOBS_IN_FLIGHT.store(1, Ordering::SeqCst);
        assert!(!try_finish_pending());
        assert_eq!(append_to_batch(vec![item.clone()]).unwrap(), 1);

        // Drained and idle: the loop may exit, and anything appended afterwards
        // is refused instead of being silently discarded by ProcessingGuard.
        assert_eq!(drain_pending().len(), 1);
        JOBS_IN_FLIGHT.store(0, Ordering::SeqCst);
        assert!(try_finish_pending());
        let err = append_to_batch(vec![item]).unwrap_err();
        assert!(err.contains("finishing"), "{err}");
    }
}
