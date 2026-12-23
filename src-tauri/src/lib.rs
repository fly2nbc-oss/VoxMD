mod audio;
mod cloud_stt;
mod config;
mod diarize;
mod dictation;
mod llm;
mod meta;
mod model_download;
mod mp3;
mod onnx_runtime;
mod paths;
mod pipeline;
mod podcast;
mod secrets;
mod settings_transfer;
mod tts;
mod update;
mod voice;
mod vulkan_runtime;

use config::AppConfig;
use dictation::MicrophoneInfo;
use llm::LlmModelInfo;
use model_download::ModelInfo;
use podcast::{EpisodeInfo, QueueItem};
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct VulkanStatus {
    /// Compiled with Cargo feature `gpu-vulkan`.
    built_with_vulkan: bool,
    /// System Vulkan loader (`libvulkan.so.1` / `vulkan-1.dll`) can be opened.
    loader_available: bool,
    /// GPU Whisper path is usable right now (`built_with_vulkan && loader_available`).
    available: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ModelCacheStats {
    files: usize,
    bytes: u64,
    /// Shown in Settings so it is obvious where the models ended up.
    dir: String,
}

#[tauri::command]
fn processing_state() -> bool {
    pipeline::is_processing()
}

#[tauri::command(async)]
fn vulkan_status() -> VulkanStatus {
    let built_with_vulkan = vulkan_runtime::built_with_vulkan();
    let loader_available = vulkan_runtime::loader_available();
    VulkanStatus {
        built_with_vulkan,
        loader_available,
        available: built_with_vulkan && loader_available,
    }
}

/// Returns available Whisper model names with cache status.
///
/// The `async` marker on this and the commands below only moves them off the
/// main thread — they touch the filesystem, `dlopen` the Vulkan loader or join a
/// capture thread, any of which freezes the window when run inline.
#[tauri::command(async)]
fn list_whisper_models() -> Vec<ModelInfo> {
    model_download::list_models()
}

/// Directory every downloaded model lives in.
#[tauri::command(async)]
fn whisper_cache_dir() -> String {
    model_download::cache_dir().to_string_lossy().into_owned()
}

/// The latest released version, read from GitHub's redirect (see `update.rs`).
/// Only called when the user has switched the update check on.
#[tauri::command]
async fn check_for_update() -> Result<String, String> {
    update::latest().await
}

/// File count and total size of the downloaded models.
#[tauri::command(async)]
fn model_cache_stats() -> ModelCacheStats {
    let stats = model_download::cache_stats();
    ModelCacheStats {
        files: stats.files,
        bytes: stats.bytes,
        dir: model_download::cache_dir().to_string_lossy().into_owned(),
    }
}

/// Deletes every downloaded model — Whisper and the diarization files.
#[tauri::command(async)]
fn clear_whisper_cache() -> Result<(), String> {
    model_download::clear_model_cache()
}

#[tauri::command]
fn cancel_transcription() {
    pipeline::request_cancel();
}

/// Resolved ISO 639-1 code when summary language is set to `system`.
#[tauri::command]
fn system_summary_language() -> String {
    config::resolve_summary_language("system")
}

/// Loads an RSS/Atom feed and returns its episodes (audio enclosures only).
#[tauri::command]
async fn fetch_podcast_feed(url: String) -> Result<Vec<EpisodeInfo>, String> {
    podcast::fetch_feed(&url).await
}

#[tauri::command]
async fn list_llm_models(config: AppConfig) -> Result<Vec<LlmModelInfo>, String> {
    llm::list_llm_models(&config).await
}

#[tauri::command]
async fn verify_api_key(config: AppConfig) -> Result<(), String> {
    llm::verify_api_key(&config).await
}

#[tauri::command]
async fn improve_text(config: AppConfig, text: String) -> Result<String, String> {
    llm::improve_text(&config, &text).await
}

/// Reads a text for narration plus directions saved next to it.
#[tauri::command(async)]
fn voice_open_text(path: String) -> Result<voice::OpenedText, String> {
    voice::open_text(std::path::Path::new(&path))
}

/// Stage directions: by the LLM when `use_llm`, otherwise from the text's own
/// structure (speaker labels, paragraphs).
#[tauri::command]
async fn voice_build_script(
    app: tauri::AppHandle,
    config: AppConfig,
    text: String,
    path: Option<String>,
    use_llm: bool,
) -> Result<voice::VoiceScript, String> {
    let path = path.map(std::path::PathBuf::from);
    voice::build_script(&app, &config, &text, path.as_deref(), use_llm).await
}

/// Stops the stage directions after the part in progress; finished parts stay
/// cached next to the text, so the next try resumes.
#[tauri::command]
fn cancel_voice_script() {
    voice::request_cancel_directions();
}

#[tauri::command(async)]
fn voice_save_script(path: String, script: voice::VoiceScript) -> Result<String, String> {
    voice::save_script(std::path::Path::new(&path), &script)
}

#[tauri::command]
async fn tts_list_models(config: AppConfig) -> Result<Vec<tts::TtsModel>, String> {
    let provider = tts::Provider::from_config(&config)?;
    provider.list_models(&tts::http_client()?).await
}

#[tauri::command]
async fn tts_list_voices(config: AppConfig) -> Result<Vec<tts::Voice>, String> {
    let provider = tts::Provider::from_config(&config)?;
    provider.list_voices(&tts::http_client()?).await
}

/// A voice sample as raw MP3 bytes (an `ArrayBuffer` on the JS side).
#[tauri::command]
async fn tts_preview(
    config: AppConfig,
    voice_id: String,
    preview_url: Option<String>,
    language: String,
    sample_text: String,
) -> Result<tauri::ipc::Response, String> {
    let provider = tts::Provider::from_config(&config)?;
    let bytes = provider
        .preview(
            &tts::http_client()?,
            &voice_id,
            preview_url.as_deref(),
            &language,
            &sample_text,
        )
        .await?;
    Ok(tauri::ipc::Response::new(bytes))
}

/// Writes all settings (as the frontend assembled them) to `path`; with a
/// non-empty password the file is encrypted. Argon2 runs here, hence `async`.
#[tauri::command(async)]
fn settings_export(
    path: String,
    settings: serde_json::Value,
    password: String,
) -> Result<(), String> {
    settings_transfer::export_to(std::path::Path::new(&path), &settings, &password)
}

/// Reads a settings file written by `settings_export`. Fixed error codes:
/// `PASSWORD_REQUIRED`, `WRONG_PASSWORD`, `NOT_A_SETTINGS_FILE`.
#[tauri::command(async)]
fn settings_import(path: String, password: String) -> Result<serde_json::Value, String> {
    settings_transfer::import_from(std::path::Path::new(&path), &password)
}

/// Reads the API keys from the OS credential store. Blocking D-Bus / Win32
/// calls, hence `async` (worker thread); may show an unlock prompt on Linux.
#[tauri::command(async)]
fn secrets_load() -> secrets::Loaded {
    secrets::load()
}

/// Writes the API keys to the OS credential store; an empty key is deleted.
/// An error means the frontend keeps the keys in the settings file instead.
#[tauri::command(async)]
fn secrets_save(keys: secrets::Keys) -> Result<(), String> {
    secrets::save(&keys)
}

#[tauri::command]
async fn tts_verify_key(config: AppConfig) -> Result<String, String> {
    let provider = tts::Provider::from_config(&config)?;
    provider.verify(&tts::http_client()?).await
}

/// Starts a narration in the background; progress arrives as `voice_progress`,
/// the end as one `voice_complete`.
#[tauri::command]
fn start_voicing(
    app: tauri::AppHandle,
    config: AppConfig,
    path: String,
    script: voice::VoiceScript,
) -> Result<(), String> {
    // Checked before claiming the slot, so a bad key fails here, synchronously.
    tts::Provider::from_config(&config)?;
    voice::begin()?;
    tauri::async_runtime::spawn(voice::run(
        app,
        config,
        std::path::PathBuf::from(path),
        script,
    ));
    Ok(())
}

#[tauri::command]
fn cancel_voicing() {
    voice::request_cancel();
}

/// Joins the finished parts of an unfinished narration into a separate MP3 and
/// returns its path. Refused while a run is writing to the same cache.
#[tauri::command(async)]
fn voice_export_parts(
    config: AppConfig,
    path: String,
    script: voice::VoiceScript,
) -> Result<String, String> {
    if voice::is_voicing() {
        return Err("A narration is already running.".to_string());
    }
    voice::export_parts(&config, std::path::Path::new(&path), &script)
        .map(|p| p.display().to_string())
}

#[tauri::command]
fn voicing_state() -> bool {
    voice::is_voicing()
}

#[tauri::command]
async fn translate_text(config: AppConfig, text: String, target: String) -> Result<String, String> {
    llm::translate_text(&config, &text, &target).await
}

#[tauri::command(async)]
fn list_microphones() -> Result<Vec<MicrophoneInfo>, String> {
    dictation::list_microphones()
}

#[tauri::command(async)]
fn start_mic_monitor(app: tauri::AppHandle, microphone_name: String) -> Result<(), String> {
    dictation::start_monitor(app, microphone_name)
}

#[tauri::command(async)]
fn stop_mic_monitor() {
    dictation::stop_monitor();
}

#[tauri::command]
async fn start_dictation(app: tauri::AppHandle, config: AppConfig) -> Result<(), String> {
    dictation::start(app, config).await
}

#[tauri::command]
fn stop_dictation() {
    dictation::stop();
}

#[tauri::command]
fn dictation_state() -> bool {
    dictation::is_running()
}

#[tauri::command]
fn append_to_batch(items: Vec<QueueItem>) -> Result<usize, String> {
    pipeline::append_to_batch(items)
}

#[tauri::command]
async fn start_transcription(
    app: tauri::AppHandle,
    items: Vec<QueueItem>,
    config: AppConfig,
) -> Result<(), String> {
    config.validate_for_run()?;
    // Claim the slot before returning, so the frontend cannot enable its Cancel
    // button while the flag is still unset. `run_batch` releases it via its guard
    // and reports the outcome through the `batch_complete` event.
    //
    // Claiming *before* the dictation check closes the window in which both
    // could start: `dictation::start` tests `is_processing()` after its own
    // compare-exchange, so whichever claims first wins and the loser backs out.
    pipeline::begin_batch()?;
    if dictation::is_running() {
        pipeline::release_batch();
        return Err("Stop dictation before starting a batch.".to_string());
    }
    pipeline::enqueue_items(items);
    tokio::spawn(async move {
        pipeline::run_batch(app, config).await;
    });
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // 1.0.x kept models under ~/.cache/voxmd/{whisper,diarize}. Move them rather
    // than making everyone re-download several gigabytes.
    paths::migrate_legacy_models(&model_download::managed_files());

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_store::Builder::default().build())
        .invoke_handler(tauri::generate_handler![
            secrets_load,
            settings_export,
            settings_import,
            secrets_save,
            start_transcription,
            cancel_transcription,
            append_to_batch,
            processing_state,
            vulkan_status,
            list_whisper_models,
            whisper_cache_dir,
            model_cache_stats,
            check_for_update,
            clear_whisper_cache,
            system_summary_language,
            fetch_podcast_feed,
            list_llm_models,
            verify_api_key,
            improve_text,
            translate_text,
            list_microphones,
            start_mic_monitor,
            stop_mic_monitor,
            start_dictation,
            stop_dictation,
            dictation_state,
            voice_open_text,
            voice_build_script,
            cancel_voice_script,
            voice_save_script,
            tts_list_voices,
            tts_list_models,
            tts_preview,
            tts_verify_key,
            start_voicing,
            cancel_voicing,
            voice_export_parts,
            voicing_state,
        ])
        .run(tauri::generate_context!())
        .expect("error while running VoxMD");
}
