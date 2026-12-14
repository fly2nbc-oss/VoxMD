import { mergeConfig } from "./configStore";
import { SECRET_FIELDS, withoutSecrets } from "./secrets";
import type { ThemeMode } from "./theme";
import type { AppConfig } from "../types";

/** File extension of an exported settings file (`settings_transfer.rs`). */
export const SETTINGS_FILE_EXT = "voxmd-settings";

/** What goes inside the file; the backend wraps (and optionally encrypts) it. */
export interface TransferPayload {
  config: AppConfig;
  /** False when the user left the keys out: importing then keeps the local ones. */
  keysIncluded: boolean;
  theme: ThemeMode;
}

export function buildPayload(
  config: AppConfig,
  includeKeys: boolean,
  theme: ThemeMode,
): TransferPayload {
  return {
    config: includeKeys ? config : withoutSecrets(config),
    keysIncluded: includeKeys,
    theme,
  };
}

function asTheme(raw: unknown): ThemeMode | null {
  return raw === "light" || raw === "dark" || raw === "system" ? raw : null;
}

/**
 * Turns an imported payload into the config to save. Unknown or missing fields
 * fall back exactly as for an old settings file (`mergeConfig`). A file
 * without keys keeps the keys of this computer.
 */
export function applyImport(
  raw: unknown,
  current: AppConfig,
): { config: AppConfig; theme: ThemeMode | null; keysIncluded: boolean } | null {
  if (!raw || typeof raw !== "object") return null;
  const payload = raw as Partial<TransferPayload>;
  if (!payload.config || typeof payload.config !== "object") return null;
  const config = mergeConfig(payload.config as Partial<AppConfig>);
  const keysIncluded = payload.keysIncluded !== false;
  if (!keysIncluded) {
    for (const f of SECRET_FIELDS) config[f] = current[f];
  }
  return { config, theme: asTheme(payload.theme), keysIncluded };
}

/** Fixed error codes from the backend → message keys. */
export function transferErrorKey(
  error: string,
):
  | "transfer.errPasswordRequired"
  | "transfer.errWrongPassword"
  | "transfer.errNotSettings"
  | null {
  switch (error) {
    case "PASSWORD_REQUIRED":
      return "transfer.errPasswordRequired";
    case "WRONG_PASSWORD":
      return "transfer.errWrongPassword";
    case "NOT_A_SETTINGS_FILE":
      return "transfer.errNotSettings";
    default:
      return null;
  }
}
