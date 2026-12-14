import { describe, expect, it } from "vitest";
import { defaultConfig } from "../defaults";
import { asTranscriptionEngine, mergeConfig } from "./configStore";
import { engineLabel, isCloudEngine, sttKey } from "./cloudStt";

describe("cloud transcription helpers", () => {
  it("defaults to local and normalises unknown engines", () => {
    expect(defaultConfig().transcriptionEngine).toBe("local");
    expect(mergeConfig({}).transcriptionEngine).toBe("local");
    expect(asTranscriptionEngine("whisper")).toBe("local");
    expect(asTranscriptionEngine(42)).toBe("local");
    expect(asTranscriptionEngine("elevenlabs")).toBe("elevenlabs");
    expect(mergeConfig({ transcriptionEngine: "xai" }).transcriptionEngine).toBe("xai");
  });

  it("needs no key for local Whisper", () => {
    expect(sttKey({ ...defaultConfig(), elevenlabsApiKey: "el", xaiApiKey: "x" })).toBe("");
  });

  it("uses the ElevenLabs key for Scribe", () => {
    const c = { ...defaultConfig(), transcriptionEngine: "elevenlabs" as const };
    expect(sttKey({ ...c, elevenlabsApiKey: " el " })).toBe("el");
    expect(sttKey(c)).toBe("");
  });

  it("falls back to the summary key only when the summary runs on xAI", () => {
    const c = { ...defaultConfig(), transcriptionEngine: "xai" as const, apiKey: "sum" };
    expect(sttKey({ ...c, xaiApiKey: " own " })).toBe("own");
    expect(sttKey(c)).toBe("");
    expect(sttKey({ ...c, llmProvider: "xai" })).toBe("sum");
    // The narration provider must not matter here.
    expect(sttKey({ ...c, llmProvider: "xai", ttsProvider: "elevenlabs" })).toBe("sum");
  });

  it("labels each engine", () => {
    expect(engineLabel("local")).toBe("Whisper (local)");
    expect(engineLabel("elevenlabs")).toBe("ElevenLabs Scribe");
    expect(engineLabel("xai")).toBe("xAI Grok");
    expect(isCloudEngine("local")).toBe(false);
    expect(isCloudEngine("xai")).toBe(true);
  });
});
