import type { AppConfig } from "../types";

/** The config fields that live in the OS credential store (`secrets.rs`). */
export const SECRET_FIELDS = ["apiKey", "elevenlabsApiKey", "xaiApiKey"] as const;
export type SecretField = (typeof SECRET_FIELDS)[number];
export type Secrets = Record<SecretField, string>;

/** Where the keys ended up: `pending` until the first answer from the backend. */
export type KeyStorage = "pending" | "keyring" | "file";

/** What `secrets_load` returns. */
export interface LoadedSecrets {
  available: boolean;
  keys: Secrets;
  error?: string;
}

export function pickSecrets(cfg: AppConfig): Secrets {
  return {
    apiKey: cfg.apiKey.trim(),
    elevenlabsApiKey: cfg.elevenlabsApiKey.trim(),
    xaiApiKey: cfg.xaiApiKey.trim(),
  };
}

export function sameSecrets(a: Secrets, b: Secrets): boolean {
  return SECRET_FIELDS.every((f) => a[f] === b[f]);
}

/** What goes into `voxmd-settings.json` while the keys are in the credential store. */
export function withoutSecrets(cfg: AppConfig): AppConfig {
  return { ...cfg, apiKey: "", elevenlabsApiKey: "", xaiApiKey: "" };
}

export function hasAnySecret(s: Secrets): boolean {
  return SECRET_FIELDS.some((f) => s[f] !== "");
}

/**
 * Combines the settings file with the credential store at start-up.
 *
 * A key still in the file wins: either it was never migrated (first start after
 * the update), or it was entered while the store was unreachable and is newer
 * than whatever the store holds. `migrate` says the file holds keys that should
 * move into the store and then be blanked in the file.
 */
export function combineLoaded(
  fileCfg: AppConfig,
  loaded: LoadedSecrets,
): { config: AppConfig; migrate: boolean } {
  if (!loaded.available) return { config: fileCfg, migrate: false };
  const file = pickSecrets(fileCfg);
  const next = { ...fileCfg };
  for (const f of SECRET_FIELDS) {
    next[f] = file[f] || (loaded.keys[f] ?? "").trim();
  }
  return { config: next, migrate: hasAnySecret(file) };
}
