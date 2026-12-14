import { describe, expect, it } from "vitest";
import { defaultConfig } from "../defaults";
import { estimateUsd, forProvider, pricePerMillion, scriptChars, ttsKey } from "./tts";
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
