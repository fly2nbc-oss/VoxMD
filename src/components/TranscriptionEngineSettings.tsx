import { invoke } from "@tauri-apps/api/core";
import { Loader2 } from "lucide-react";
import { useState, type ReactNode } from "react";
import { useT } from "../i18n/I18nProvider";
import { engineLabel, isCloudEngine, sttKey, TRANSCRIPTION_ENGINES } from "../lib/cloudStt";
import { toMsg } from "../lib/jobs";
import { TTS_KEY_URLS } from "../lib/tts";
import type { KeyStorage } from "../lib/secrets";
import { KeyLink } from "./KeyLink";
import { KeyStorageHint } from "./KeyStorageHint";
import { Swap } from "./Swap";
import type { AppConfig, TranscriptionEngine } from "../types";

interface Props {
  config: AppConfig;
  ring: (id: string) => string;
  set: <K extends keyof AppConfig>(key: K, value: AppConfig[K]) => void;
  keyStorage: KeyStorage;
  /** Whisper model picker; a cloud engine shows its key in the same place. */
  modelField: ReactNode;
  /** Sits beside the model or key and never moves. */
  languageField: ReactNode;
}

/**
 * Settings ▸ Transcription, top: local Whisper or a cloud engine, then the
 * Whisper model or that engine's key in one shared place, so switching the
 * engine moves nothing. The key fields are the ones Narrate uses, so one key
 * serves both; Verify asks the same backend check Narrate does.
 */
export function TranscriptionEngineSettings({
  config,
  ring,
  set,
  keyStorage,
  modelField,
  languageField,
}: Props) {
  const { t } = useT();
  const [verifying, setVerifying] = useState(false);
  const [verifyMsg, setVerifyMsg] = useState("");
  const [verifyOk, setVerifyOk] = useState<boolean | null>(null);
  const engine = config.transcriptionEngine;

  const choose = (e: TranscriptionEngine) => {
    setVerifyMsg("");
    setVerifyOk(null);
    set("transcriptionEngine", e);
  };

  const verify = async () => {
    if (!isCloudEngine(engine)) return;
    setVerifying(true);
    setVerifyMsg("");
    try {
      const msg = await invoke<string>("tts_verify_key", {
        config: { ...config, ttsProvider: engine },
      });
      setVerifyOk(true);
      setVerifyMsg(msg);
    } catch (e) {
      setVerifyOk(false);
      setVerifyMsg(toMsg(e));
    } finally {
      setVerifying(false);
    }
  };

  const keyField = (provider: "elevenlabs" | "xai") => {
    const xai = provider === "xai";
    const active = engine === provider;
    const reusesSummaryKey = xai && !config.xaiApiKey.trim() && config.llmProvider === "xai";
    const usableKey = sttKey({ ...config, transcriptionEngine: provider });
    return (
      <div className={`field${active ? ring(xai ? "xaiApiKey" : "elevenlabsApiKey") : ""}`}>
        <label className="field-label" htmlFor={`sttKey-${provider}`}>
          {xai ? t("settings.xaiKey") : t("settings.elevenlabsKey")}
        </label>
        <div className="input-with-button">
          <input
            id={`sttKey-${provider}`}
            className="input"
            type="password"
            autoComplete="off"
            placeholder={reusesSummaryKey ? t("settings.xaiKeyReuse") : ""}
            value={xai ? config.xaiApiKey : config.elevenlabsApiKey}
            onChange={(e) => {
              setVerifyMsg("");
              setVerifyOk(null);
              set(xai ? "xaiApiKey" : "elevenlabsApiKey", e.target.value);
            }}
          />
          <button
            type="button"
            className="btn-secondary btn-sm nowrap"
            disabled={!usableKey || verifying}
            onClick={() => void verify()}
            title={t("settings.verifyTitle")}
          >
            {verifying ? <Loader2 size={16} className="icon spin" aria-hidden /> : null}
            {verifying ? t("settings.verifying") : t("settings.verify")}
          </button>
        </div>
        {active && verifyMsg ? (
          <p className={`field-hint${verifyOk === false ? " field-hint-warn" : ""}`}>{verifyMsg}</p>
        ) : !usableKey ? (
          <p className="field-hint field-hint-warn">{t("settings.sttNeedKey")}</p>
        ) : (
          <p className="field-hint">
            {reusesSummaryKey ? t("settings.xaiKeyReuseHint") : t("settings.sttKeyShared")}
          </p>
        )}
        <KeyStorageHint storage={keyStorage} />
        <KeyLink
          url={TTS_KEY_URLS[provider]}
          label={t("settings.getKey", { provider: xai ? "xAI" : "ElevenLabs" })}
        />
      </div>
    );
  };

  return (
    <>
      <div className={`field${ring("transcriptionEngine")}`}>
        <span className="field-label">{t("settings.sttEngine")}</span>
        <div className="segmented" role="radiogroup" aria-label={t("settings.sttEngine")}>
          {TRANSCRIPTION_ENGINES.map((e) => (
            <button
              key={e}
              type="button"
              role="radio"
              aria-checked={engine === e}
              className={`segmented-btn${engine === e ? " is-active" : ""}`}
              onClick={() => choose(e)}
            >
              {e === "local" ? t("settings.sttEngineLocal") : engineLabel(e)}
            </button>
          ))}
        </div>
        <Swap
          active={engine}
          variants={TRANSCRIPTION_ENGINES.map(
            (e) =>
              [
                e,
                <p key={e} className={`field-hint${isCloudEngine(e) ? " field-hint-warn" : ""}`}>
                  {isCloudEngine(e)
                    ? t("settings.sttCloudPrivacy", { provider: engineLabel(e) })
                    : t("settings.sttEngineLocalHint")}
                </p>,
              ] as const,
          )}
        />
      </div>

      <div className="settings-grid">
        <div className={ring("whisperModel").trim() || undefined}>
          <Swap
            active={engine}
            variants={[
              ["local", modelField],
              ["elevenlabs", keyField("elevenlabs")],
              ["xai", keyField("xai")],
            ]}
          />
        </div>
        {languageField}
      </div>
    </>
  );
}
