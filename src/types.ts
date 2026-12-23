import type { UiLanguageSetting } from "./i18n";

export type LlmProvider =
  | "deepseek"
  | "openrouter"
  | "openai"
  | "anthropic"
  | "google"
  | "mistral"
  | "groq"
  | "xai"
  | "together"
  | "ollama"
  | "lmstudio"
  | "custom";

export type AppMode = "queue" | "dictation" | "voice";

export type TtsProvider = "elevenlabs" | "xai";

/** Who transcribes a batch: local Whisper or a cloud provider. Dictation stays local. */
export type TranscriptionEngine = "local" | "elevenlabs" | "xai";

export interface AppConfig {
  apiKey: string;
  apiBaseUrl: string;
  apiModel: string;
  /** Which catalog fills the model list; `custom` leaves URL and model as free text. */
  llmProvider: LlmProvider;
  /** Batch transcription engine; cloud engines upload the audio to the provider. */
  transcriptionEngine: TranscriptionEngine;
  /** Model name ("turbo", "large-v3", …) or absolute path to local .bin/.gguf file */
  whisperModel: string;
  /** `"auto"` for Whisper language detection, or ISO 639-1 code (e.g. `de`). */
  language: string;
  /** `"system"` or ISO 639-1 code for LLM summary output */
  summaryLanguage: string;
  useGpu: boolean;
  /** After a successful export, delete the audio file only — never the Markdown. */
  deleteSourceAfterSuccess: boolean;
  /** Markdown output: metadata block (episode/file info) at the top. */
  includeMeta: boolean;
  /** Markdown output: LLM summary. Only effective when an API key is set; skipped otherwise. */
  includeSummary: boolean;
  /** Markdown output: raw Whisper transcript section. */
  includeTranscript: boolean;
  /** Keep the machine from idle-sleeping while a batch runs. */
  preventSleep: boolean;
  /** Label Whisper lines with pyannote speaker turns. */
  diarizationEnabled: boolean;
  /** 0 = let clustering decide (at most 8); 1–8 = exact speaker count. */
  maxSpeakers: number;
  /** Whisper preset (or path) used only for live dictation. */
  dictationModel: string;
  /** Empty string = system default input device. */
  microphoneName: string;
  /** UI locale: `system` follows the OS, otherwise an `UI_LANGUAGES` code. */
  uiLanguage: UiLanguageSetting;
  /** Last used output folder for podcast episode Markdown files. */
  podcastOutputDir: string;
  /** Recently used podcast feed URL + output directory pairs (UI only). */
  podcastRecents: PodcastRecent[];
  /** Narration provider. */
  ttsProvider: TtsProvider;
  elevenlabsApiKey: string;
  /** ElevenLabs model id (`eleven_v4`, …). */
  elevenlabsModel: string;
  /** xAI key for narration; empty reuses the summary key when that is xAI too. */
  xaiApiKey: string;
}

/** One voice of the narration provider (`tts.rs::Voice`). */
export interface TtsVoice {
  id: string;
  name: string;
  language?: string | null;
  description?: string | null;
  previewUrl?: string | null;
}

export interface VoiceSpeaker {
  id: string;
  name: string;
  description: string;
  voiceId?: string | null;
  voiceName?: string | null;
}

export interface VoiceSegment {
  speaker: string;
  text: string;
  tags: string[];
  pauseAfterMs: number;
}

/** Stage directions, saved next to the text (`voice.rs::VoiceScript`). */
export interface VoiceScript {
  version: number;
  language: string;
  speakers: VoiceSpeaker[];
  segments: VoiceSegment[];
  voiceMode: "single" | "perSpeaker";
  singleVoiceId?: string | null;
  singleVoiceName?: string | null;
  provider: string;
  outputFile?: string | null;
  madeBy: string;
  /** Parts the AI could not direct, split plainly instead (absent when 0). */
  plainParts?: number;
}

export interface OpenedText {
  path: string;
  title: string;
  text: string;
  chars: number;
  script: VoiceScript | null;
  scriptPath: string;
}

export interface VoiceProgressPayload {
  stage: "analyze" | "speak";
  done: number;
  total: number;
  message: string;
  /** Seconds left, estimated in the frontend from the pace so far (`lib/tts.ts`). */
  etaS?: number | null;
}

export interface VoiceCompletePayload {
  outputPath?: string;
  error?: string;
  cancelled?: boolean;
  /** Why a run failed (`failure_reason` in `voice.rs`). */
  reason?: VoiceFailureReason;
  /** Finished pieces from the start of the text, and how many it has. */
  partsDone?: number;
  partsTotal?: number;
  /** The text the unfinished run belongs to. */
  textPath?: string;
}

export type VoiceFailureReason = "keyLimit" | "quota" | "key" | "busy" | "network" | "other";

/** One entry in the podcast-dialog recent list. */
export interface PodcastRecent {
  feedUrl: string;
  outputDir: string;
  /** Feed title from the last successful load, if known. */
  feedTitle?: string;
}

export interface EpisodeMeta {
  feedTitle: string;
  title: string;
  date?: string | null;
  link?: string | null;
  /** Target folder for the generated .md (episodes have no local source). */
  outputDir: string;
}

/** One entry in the processing queue: a local audio file or a podcast episode. */
export interface QueueItem {
  /** Stable key: local path or episode audio URL. */
  id: string;
  kind: "local" | "podcast";
  /** Local file path or episode audio URL. */
  source: string;
  displayName: string;
  episode?: EpisodeMeta | null;
}

/** Payload of the `job_progress` event (`pipeline.rs::JobProgressPayload`). */
export interface JobProgressPayload {
  /** Queue item id — the field is named `path` for historical reasons. */
  path: string;
  displayName: string;
  /** queued, download, whisper, diarize, llm, done, skipped, error */
  stage: string;
  whisperPct?: number;
  downloadPct?: number;
  overall?: { completed: number; total: number; pct: number };
  message?: string;
  /** Markdown the row produced (`done`) or already had (`skipped` because it
   *  exists). Absent for a cancelled skip, which is how the two are told apart. */
  outputPath?: string;
}

/** One row of the queue table: the latest progress payload for that item. */
export type JobRow = JobProgressPayload;

/** Payload of the `batch_complete` event. */
export interface BatchCompletePayload {
  total: number;
  cancelled?: boolean;
  error?: string;
}

/** Payload of the `model_download_progress` event. */
export interface ModelDownloadPayload {
  stage: string;
  model?: string;
  downloaded?: number;
  total?: number;
  pct?: number;
}

/** Disk use of the downloaded models (`model_cache_stats`). */
export interface ModelCacheStats {
  files: number;
  bytes: number;
  /** Where they live, shown so it is obvious what "free up space" deletes. */
  dir: string;
}

/** One entry in the whisper model dropdown (`list_whisper_models`). */
export interface WhisperModelInfo {
  name: string;
  sizeHint: string;
  cached: boolean;
}

/** A failed queue entry, collected for the error panel. */
export interface JobError {
  id: string;
  displayName: string;
  message: string;
}

/** Episode as returned by the `fetch_podcast_feed` command. */
export interface EpisodeInfo {
  feedTitle: string;
  title: string;
  date?: string | null;
  link?: string | null;
  audioUrl: string;
}

/** One chat-model id from `list_llm_models`. */
export interface LlmModelInfo {
  id: string;
}

/** One capture device from `list_microphones`. */
export interface MicrophoneInfo {
  name: string;
  isDefault: boolean;
}

/** Payload of the `dictation_status` event. */
export interface DictationStatusPayload {
  stage: string;
  message?: string;
}
