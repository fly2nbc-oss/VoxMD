import { invoke } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import { Download, Loader2, Upload } from "lucide-react";
import { useState } from "react";
import { useT } from "../i18n/I18nProvider";
import { toMsg } from "../lib/jobs";
import {
  applyImport,
  buildPayload,
  SETTINGS_FILE_EXT,
  transferErrorKey,
} from "../lib/settingsTransfer";
import type { ThemeMode } from "../lib/theme";
import type { AppConfig } from "../types";

interface Props {
  config: AppConfig;
  themeMode: ThemeMode;
  /** Saves the imported settings at once (keys go to the keychain as usual). */
  onImport: (config: AppConfig, theme: ThemeMode | null) => Promise<void>;
}

/** Settings ▸ About: export everything to one file, import it on another computer. */
export function SettingsTransfer({ config, themeMode, onImport }: Props) {
  const { t } = useT();
  const [includeKeys, setIncludeKeys] = useState(true);
  const [password, setPassword] = useState("");
  const [busy, setBusy] = useState<"export" | "import" | null>(null);
  const [msg, setMsg] = useState<{ text: string; warn: boolean } | null>(null);

  const fail = (e: unknown) => {
    const raw = toMsg(e);
    const key = transferErrorKey(raw);
    setMsg({ text: key ? t(key) : t("transfer.failed", { error: raw }), warn: true });
  };

  const doExport = async () => {
    setMsg(null);
    const path = await save({
      defaultPath: `VoxMD.${SETTINGS_FILE_EXT}`,
      filters: [{ name: "VoxMD", extensions: [SETTINGS_FILE_EXT] }],
    });
    if (!path) return;
    setBusy("export");
    try {
      await invoke("settings_export", {
        path,
        settings: buildPayload(config, includeKeys, themeMode),
        password: includeKeys ? password : "",
      });
      setMsg({ text: t("transfer.exported", { path }), warn: false });
    } catch (e) {
      fail(e);
    } finally {
      setBusy(null);
    }
  };

  const doImport = async () => {
    setMsg(null);
    const path = await open({
      multiple: false,
      directory: false,
      filters: [{ name: "VoxMD", extensions: [SETTINGS_FILE_EXT, "json"] }],
    });
    if (typeof path !== "string") return;
    setBusy("import");
    try {
      const raw = await invoke<unknown>("settings_import", { path, password });
      const res = applyImport(raw, config);
      if (!res) {
        setMsg({ text: t("transfer.errNotSettings"), warn: true });
        return;
      }
      await onImport(res.config, res.theme);
      setMsg({
        text: res.keysIncluded ? t("transfer.imported") : t("transfer.importedNoKeys"),
        warn: false,
      });
    } catch (e) {
      fail(e);
    } finally {
      setBusy(null);
    }
  };

  const plainKeys = includeKeys && password === "";

  return (
    <div className="field" data-field="transfer">
      <span className="field-label">{t("transfer.title")}</span>
      <p className="field-hint">{t("transfer.hint")}</p>
      <label className="checkbox-row">
        <input
          type="checkbox"
          checked={includeKeys}
          onChange={(e) => setIncludeKeys(e.target.checked)}
        />
        <span>{t("transfer.includeKeys")}</span>
      </label>
      <div className="field settings-narrow">
        <label className="field-label" htmlFor="transferPassword">
          {t("transfer.password")}
        </label>
        <input
          id="transferPassword"
          className="input"
          type="password"
          autoComplete="new-password"
          value={password}
          onChange={(e) => setPassword(e.target.value)}
        />
        <p className={`field-hint${plainKeys ? " field-hint-warn" : ""}`}>
          {plainKeys ? t("transfer.plainWarning") : t("transfer.passwordHint")}
        </p>
      </div>
      <div className="update-status">
        <button
          type="button"
          className="btn-secondary btn-sm"
          disabled={busy !== null}
          onClick={() => void doExport().catch(fail)}
        >
          {busy === "export" ? (
            <Loader2 size={16} className="icon spin" aria-hidden />
          ) : (
            <Upload size={16} className="icon" aria-hidden />
          )}
          {t("transfer.export")}
        </button>
        <button
          type="button"
          className="btn-secondary btn-sm"
          disabled={busy !== null}
          onClick={() => void doImport().catch(fail)}
        >
          {busy === "import" ? (
            <Loader2 size={16} className="icon spin" aria-hidden />
          ) : (
            <Download size={16} className="icon" aria-hidden />
          )}
          {t("transfer.import")}
        </button>
      </div>
      {msg ? (
        <p className={`field-hint${msg.warn ? " field-hint-warn" : ""}`} aria-live="polite">
          {msg.text}
        </p>
      ) : null}
    </div>
  );
}
