import type { AppConfig, TtsProvider, VoiceScript } from "../types";

/**
 * ElevenLabs models offered in Settings. Audio tags ([whispers], [excited])
 * only work on v3/v4; the others read them aloud, so the backend drops them.
 */
export const ELEVENLABS_MODELS: Array<{ id: string; label: string }> = [
  { id: "eleven_v4", label: "Eleven v4" },
  { id: "eleven_v3", label: "Eleven v3" },
  { id: "eleven_multilingual_v2", label: "Multilingual v2" },
  { id: "eleven_flash_v2_5", label: "Flash v2.5" },
];

/**
 * US dollars per million characters, as published in December 2026. Neither
 * provider has a price API, so the estimate uses these fixed values and the UI
 * says it is an estimate. ElevenLabs bills v4/v3/Multilingual at $0.08 and
 * Flash at $0.04 per 1 000 characters; xAI bills $15 per million.
 */
export function pricePerMillion(config: AppConfig): number {
  if (config.ttsProvider === "xai") return 15;
  return config.elevenlabsModel.startsWith("eleven_flash") ? 40 : 80;
}

export function estimateUsd(chars: number, config: AppConfig): number {
  return (chars / 1_000_000) * pricePerMillion(config);
}

/** Characters billed for a script: the spoken text, tags and labels excluded. */
export function scriptChars(script: VoiceScript): number {
  return script.segments.reduce((n, s) => n + s.text.trim().length, 0);
}

/** The key narration will use; mirrors `AppConfig::xai_tts_key` in Rust. */
export function ttsKey(config: AppConfig): string {
  if (config.ttsProvider === "xai") {
    if (config.xaiApiKey.trim()) return config.xaiApiKey.trim();
    return config.llmProvider === "xai" ? config.apiKey.trim() : "";
  }
  return config.elevenlabsApiKey.trim();
}

export function providerLabel(p: TtsProvider): string {
  return p === "xai" ? "xAI Grok" : "ElevenLabs";
}

/** Voice ids belong to one provider; a script made for another loses them. */
export function forProvider(script: VoiceScript, provider: TtsProvider): VoiceScript {
  if (!script.provider || script.provider === provider) return { ...script, provider };
  return {
    ...script,
    provider,
    singleVoiceId: null,
    singleVoiceName: null,
    speakers: script.speakers.map((s) => ({ ...s, voiceId: null, voiceName: null })),
  };
}

export function formatUsd(value: number, locale: string): string {
  return new Intl.NumberFormat(locale, {
    style: "currency",
    currency: "USD",
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
  }).format(value);
}
