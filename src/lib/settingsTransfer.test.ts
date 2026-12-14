import { describe, expect, it } from "vitest";
import { defaultConfig } from "../defaults";
import { applyImport, buildPayload, transferErrorKey } from "./settingsTransfer";

const withKeys = { ...defaultConfig(), apiKey: "sk", elevenlabsApiKey: "el", xaiApiKey: "x", language: "de" };

describe("buildPayload", () => {
  it("carries the keys only when asked", () => {
    expect(buildPayload(withKeys, true, "dark").config.apiKey).toBe("sk");
    const without = buildPayload(withKeys, false, "dark");
    expect(without.config.apiKey).toBe("");
    expect(without.config.language).toBe("de");
    expect(without.keysIncluded).toBe(false);
  });
});

describe("applyImport", () => {
  it("round-trips a full export", () => {
    const res = applyImport(buildPayload(withKeys, true, "light"), defaultConfig());
    expect(res?.config).toEqual(withKeys);
    expect(res?.theme).toBe("light");
  });

  it("keeps this computer's keys when the file has none", () => {
    const here = { ...defaultConfig(), apiKey: "local" };
    const res = applyImport(buildPayload(withKeys, false, "system"), here);
    expect(res?.config.apiKey).toBe("local");
    expect(res?.config.language).toBe("de");
  });

  it("rejects payloads without a config and ignores an unknown theme", () => {
    expect(applyImport(null, defaultConfig())).toBeNull();
    expect(applyImport({ theme: "dark" }, defaultConfig())).toBeNull();
    expect(applyImport({ config: {}, theme: "neon" }, defaultConfig())?.theme).toBeNull();
  });
});

describe("transferErrorKey", () => {
  it("maps the backend codes and nothing else", () => {
    expect(transferErrorKey("WRONG_PASSWORD")).toBe("transfer.errWrongPassword");
    expect(transferErrorKey("Could not read x")).toBeNull();
  });
});
