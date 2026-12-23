import type { MessageKey } from "../i18n";
import type {
  AppConfig,
  TtsProvider,
  VoiceCompletePayload,
  VoiceFailureReason,
  VoiceProgressPayload,
  VoiceScript,
} from "../types";

/**
 * ElevenLabs models offered in Settings until the account's own list
 * (`tts_list_models`) has arrived, and whenever it cannot be fetched. Audio tags ([whispers], [excited])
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
  const m = config.elevenlabsModel;
  return m.startsWith("eleven_flash") || m.startsWith("eleven_turbo") ? 40 : 80;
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

/**
 * Whether a finished run leaves something to say: every failure does, a cancel
 * only when there are finished parts to continue from or to save.
 */
export function isUnfinished(r: VoiceCompletePayload): boolean {
  if (r.outputPath) return false;
  return r.cancelled ? (r.partsDone ?? 0) > 0 : !!r.error;
}

/** What the user can do about a failure; `null` leaves the provider's message to speak for itself. */
export function failureAdvice(reason: VoiceFailureReason | undefined): MessageKey | null {
  switch (reason) {
    case "keyLimit":
      return "voice.whyKeyLimit";
    case "quota":
      return "voice.whyQuota";
    case "key":
      return "voice.whyKey";
    case "busy":
      return "voice.whyBusy";
    case "network":
      return "voice.whyNetwork";
    default:
      return null;
  }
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

/** Where each voice provider hands out API keys. Checked 2026-12-14. */
export const TTS_KEY_URLS: Record<TtsProvider, string> = {
  elevenlabs: "https://elevenlabs.io/app/developers/api-keys",
  xai: "https://console.x.ai",
};

/** Where a stage's pace is measured from. */
export interface EtaTrack {
  stage: string;
  t0: number;
  d0: number;
}

/** Starts a new measurement when the stage changes or progress goes back. */
export function trackEta(
  prev: EtaTrack | null,
  p: Pick<VoiceProgressPayload, "stage" | "done">,
  now: number,
): EtaTrack {
  if (!prev || prev.stage !== p.stage || p.done < prev.d0) {
    return { stage: p.stage, t0: now, d0: p.done };
  }
  return prev;
}

/**
 * Seconds left at the pace since `track` began, or null while there is too
 * little to go on (under 10 s or nothing done yet). Pieces taken from the cache
 * make the first minutes look fast; the estimate settles as real requests run.
 */
export function etaSeconds(
  track: EtaTrack,
  p: Pick<VoiceProgressPayload, "done" | "total">,
  now: number,
): number | null {
  const elapsed = (now - track.t0) / 1000;
  const progressed = p.done - track.d0;
  if (elapsed < 10 || progressed <= 0 || p.total <= p.done) return null;
  return Math.round(((p.total - p.done) * elapsed) / progressed);
}

/** Segments shown per page in the directions editor. */
export const SEGMENTS_PER_PAGE = 50;
