import { describe, expect, it } from "vitest";
import { defaultConfig } from "../defaults";
import {
  estimateUsd,
  etaSeconds,
  failureAdvice,
  forProvider,
  isUnfinished,
  pricePerMillion,
  scriptChars,
  trackEta,
  ttsKey,
} from "./tts";
import type { VoiceScript } from "../types";

const script: VoiceScript = {
  version: 1,
  language: "de",
  speakers: [{ id: "s1", name: "A", description: "", voiceId: "v1", voiceName: "Eve" }],
  segments: [
    { speaker: "s1", text: " Hallo ", tags: ["calm"], pauseAfterMs: 300 },
    { speaker: "s1", text: "Welt", tags: [], pauseAfterMs: 0 },
  ],
  voiceMode: "perSpeaker",
  singleVoiceId: "v1",
  singleVoiceName: "Eve",
  provider: "elevenlabs",
  outputFile: null,
  madeBy: "plain",
};

describe("tts helpers", () => {
  it("prices Flash at half and xAI lower", () => {
    const c = defaultConfig();
    expect(pricePerMillion(c)).toBe(80);
    expect(pricePerMillion({ ...c, elevenlabsModel: "eleven_flash_v2_5" })).toBe(40);
    expect(pricePerMillion({ ...c, ttsProvider: "xai" })).toBe(15);
    expect(estimateUsd(1_000_000, c)).toBeCloseTo(80);
  });

  it("counts only spoken text", () => {
    expect(scriptChars(script)).toBe(9);
  });

  it("reuses the summary key for xAI only when the summary uses xAI", () => {
    const c = { ...defaultConfig(), ttsProvider: "xai" as const, apiKey: "k" };
    expect(ttsKey(c)).toBe("");
    expect(ttsKey({ ...c, llmProvider: "xai" })).toBe("k");
    expect(ttsKey({ ...c, llmProvider: "xai", xaiApiKey: "own" })).toBe("own");
  });

  it("drops voice ids when the provider changes", () => {
    const next = forProvider(script, "xai");
    expect(next.provider).toBe("xai");
    expect(next.singleVoiceId).toBeNull();
    expect(next.speakers[0].voiceId).toBeNull();
    expect(forProvider(script, "elevenlabs").speakers[0].voiceId).toBe("v1");
  });
});

describe("eta", () => {
  it("waits for 10 s of pace, then projects the rest", () => {
    const t = trackEta(null, { stage: "speak", done: 0 }, 0);
    expect(etaSeconds(t, { done: 100, total: 1000 }, 5_000)).toBeNull();
    expect(etaSeconds(t, { done: 100, total: 1000 }, 20_000)).toBe(180);
  });

  it("restarts on a new stage or when progress goes back", () => {
    const a = trackEta(null, { stage: "analyze", done: 3 }, 0);
    expect(trackEta(a, { stage: "analyze", done: 5 }, 1)).toBe(a);
    expect(trackEta(a, { stage: "speak", done: 0 }, 2).stage).toBe("speak");
    expect(trackEta(a, { stage: "analyze", done: 1 }, 3).d0).toBe(1);
  });
});

describe("unfinished narration", () => {
  it("reports every failure, and a cancel only when parts are finished", () => {
    expect(isUnfinished({ outputPath: "a.mp3" })).toBe(false);
    expect(isUnfinished({ error: "ElevenLabs: HTTP 401", partsDone: 0 })).toBe(true);
    expect(isUnfinished({ error: "Cancelled.", cancelled: true, partsDone: 0 })).toBe(false);
    expect(isUnfinished({ error: "Cancelled.", cancelled: true, partsDone: 3 })).toBe(true);
  });

  it("has advice for the known causes and none for the rest", () => {
    expect(failureAdvice("keyLimit")).toBe("voice.whyKeyLimit");
    expect(failureAdvice("quota")).toBe("voice.whyQuota");
    expect(failureAdvice("other")).toBeNull();
    expect(failureAdvice(undefined)).toBeNull();
  });
});
