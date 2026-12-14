import { describe, expect, it } from "vitest";
import { defaultConfig } from "../defaults";
import { combineLoaded, pickSecrets, sameSecrets, withoutSecrets } from "./secrets";

const none = { apiKey: "", elevenlabsApiKey: "", xaiApiKey: "" };

describe("combineLoaded", () => {
  it("takes keys from the credential store when the file has none", () => {
    const { config, migrate } = combineLoaded(defaultConfig(), {
      available: true,
      keys: { apiKey: "sk", elevenlabsApiKey: "el", xaiApiKey: "" },
    });
    expect(pickSecrets(config)).toEqual({ apiKey: "sk", elevenlabsApiKey: "el", xaiApiKey: "" });
    expect(migrate).toBe(false);
  });

  it("migrates keys still in the file, and the file wins over the store", () => {
    const file = { ...defaultConfig(), apiKey: "new" };
    const { config, migrate } = combineLoaded(file, {
      available: true,
      keys: { apiKey: "old", elevenlabsApiKey: "el", xaiApiKey: "" },
    });
    expect(config.apiKey).toBe("new");
    expect(config.elevenlabsApiKey).toBe("el");
    expect(migrate).toBe(true);
  });

  it("keeps the file untouched when the store is unavailable", () => {
    const file = { ...defaultConfig(), xaiApiKey: "x" };
    const { config, migrate } = combineLoaded(file, { available: false, keys: none });
    expect(config).toEqual(file);
    expect(migrate).toBe(false);
  });
});

describe("withoutSecrets", () => {
  it("blanks exactly the three keys", () => {
    const cfg = { ...defaultConfig(), apiKey: "a", elevenlabsApiKey: "b", xaiApiKey: "c" };
    const stripped = withoutSecrets(cfg);
    expect(pickSecrets(stripped)).toEqual(none);
    expect({ ...stripped, apiKey: "a", elevenlabsApiKey: "b", xaiApiKey: "c" }).toEqual(cfg);
  });
});

describe("sameSecrets", () => {
  it("ignores surrounding whitespace via pickSecrets", () => {
    const a = pickSecrets({ ...defaultConfig(), apiKey: " sk " });
    const b = pickSecrets({ ...defaultConfig(), apiKey: "sk" });
    expect(sameSecrets(a, b)).toBe(true);
  });
});
