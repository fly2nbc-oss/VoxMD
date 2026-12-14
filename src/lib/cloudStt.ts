import type { AppConfig, TranscriptionEngine } from "../types";

export const TRANSCRIPTION_ENGINES: TranscriptionEngine[] = ["local", "elevenlabs", "xai"];

export function isCloudEngine(engine: TranscriptionEngine): engine is "elevenlabs" | "xai" {
  return engine !== "local";
}

/**
 * The key a cloud engine will use for batch transcription. Same rule as
 * `ttsKey`: the xAI key falls back to the summary key when the summary
 * provider is xAI too. Empty for local Whisper, which needs none.
 */
export function sttKey(config: AppConfig): string {
  switch (config.transcriptionEngine) {
    case "elevenlabs":
      return config.elevenlabsApiKey.trim();
    case "xai":
      if (config.xaiApiKey.trim()) return config.xaiApiKey.trim();
      return config.llmProvider === "xai" ? config.apiKey.trim() : "";
    default:
      return "";
  }
}

export function engineLabel(engine: TranscriptionEngine): string {
  switch (engine) {
    case "elevenlabs":
      return "ElevenLabs Scribe";
    case "xai":
      return "xAI Grok";
    default:
      return "Whisper (local)";
  }
}
