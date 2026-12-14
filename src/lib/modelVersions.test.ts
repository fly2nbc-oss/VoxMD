import { describe, expect, it } from "vitest";
import { newestModels, parseModelId } from "./modelVersions";

const keep = (ids: string[]) => newestModels(ids).sort();

describe("newestModels", () => {
  it("keeps the newest generation per family (OpenAI)", () => {
    expect(
      keep([
        "gpt-4o",
        "gpt-4o-2024-08-06",
        "gpt-4.1",
        "gpt-5",
        "gpt-5-2025-08-07",
        "gpt-5.1",
        "gpt-4o-mini",
        "gpt-5-mini",
        "o1",
        "o3",
        "o3-mini",
        "o4-mini",
      ]),
    ).toEqual(["gpt-5-mini", "gpt-5.1", "o3", "o4-mini"]);
  });

  it("drops dated snapshots and older Claude versions", () => {
    expect(
      keep([
        "claude-opus-4-20250514",
        "claude-opus-4-1-20250805",
        "claude-opus-5-5",
        "claude-sonnet-4-5-20250929",
        "claude-sonnet-5-5",
        "claude-3-5-haiku-20241022",
        "claude-haiku-5-5",
      ]),
    ).toEqual(["claude-haiku-5-5", "claude-opus-5-5", "claude-sonnet-5-5"]);
  });

  it("prefers -latest over snapshots and stable over a preview of the same version", () => {
    expect(keep(["mistral-large-2411", "mistral-large-latest", "mistral-small-2506"])).toEqual([
      "mistral-large-latest",
      "mistral-small-2506",
    ]);
    expect(keep(["gemini-2.5-pro", "gemini-2.5-pro-preview-05-06", "gemini-2.0-flash", "gemini-2.5-flash", "gemini-2.5-flash-lite"])).toEqual([
      "gemini-2.5-flash",
      "gemini-2.5-flash-lite",
      "gemini-2.5-pro",
    ]);
    expect(keep(["gemini-2.5-pro", "gemini-3-pro-preview"])).toEqual(["gemini-3-pro-preview"]);
  });

  it("keeps sizes, vendors and tags apart", () => {
    expect(
      keep([
        "llama-3.1-8b-instant",
        "llama-3.3-70b-versatile",
        "meta-llama/llama-3.3-70b-instruct",
        "meta-llama/llama-3.3-70b-instruct:free",
        "meta-llama/llama-3.1-70b-instruct",
      ]),
    ).toEqual([
      "llama-3.1-8b-instant",
      "llama-3.3-70b-versatile",
      "meta-llama/llama-3.3-70b-instruct",
      "meta-llama/llama-3.3-70b-instruct:free",
    ]);
  });

  it("reads ElevenLabs ids", () => {
    expect(
      keep([
        "eleven_v3",
        "eleven_v4",
        "eleven_multilingual_v1",
        "eleven_multilingual_v2",
        "eleven_flash_v2",
        "eleven_flash_v2_5",
        "eleven_turbo_v2_5",
      ]),
    ).toEqual(["eleven_flash_v2_5", "eleven_multilingual_v2", "eleven_turbo_v2_5", "eleven_v4"]);
  });

  it("leaves unversioned ids alone and keeps the input order", () => {
    expect(newestModels(["deepseek-reasoner", "deepseek-chat"])).toEqual(["deepseek-reasoner", "deepseek-chat"]);
    expect(parseModelId("grok-4-1-fast-reasoning").family).toBe("grok-fast-reasoning");
  });
});
