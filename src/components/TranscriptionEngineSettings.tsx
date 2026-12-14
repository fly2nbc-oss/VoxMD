import { invoke } from "@tauri-apps/api/core";
import { Loader2 } from "lucide-react";
import { useState } from "react";
import { useT } from "../i18n/I18nProvider";
import { engineLabel, isCloudEngine, sttKey, TRANSCRIPTION_ENGINES } from "../lib/cloudStt";
import { toMsg } from "../lib/jobs";
import { TTS_KEY_URLS } from "../lib/tts";
import type { KeyStorage } from "../lib/secrets";
import { KeyLink } from "./KeyLink";
import { KeyStorageHint } from "./KeyStorageHint";
import type { AppConfig, TranscriptionEngine } from "../types";

interface Props {
  config: AppConfig;
  ring: (id: string) => string;
  set: <K extends keyof AppConfig>(key: K, value: AppConfig[K]) => void;
  keyStorage: KeyStorage;
}

/**
 * Settings ▸ Transcription, top: local Whisper or a cloud engine, and for a
 * cloud engine its key. The key fields are the ones Narrate uses, so one key
 * serves both; Verify asks the same backend check Narrate does.
 */
export function TranscriptionEngineSettings({ config, ring, set, keyStorage }: Props) {
  const { t } = useT();
  const [verifying, setVerifying] = useState(false);
  const [verifyMsg, setVerifyMsg] = useState("");
  const [verifyOk, setVerifyOk] = useState<boolean | null>(null);
  const engine = config.transcriptionEngine;
  const xai = engine === "xai";
  const reusesSummaryKey = xai && !config.xaiApiKey.trim() && config.llmProvider === "xai";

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

  return (
    <div className="settings-grid">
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
        {isCloudEngine(engine) ? (
          <p className="field-hint field-hint-warn">
            {t("settings.sttCloudPrivacy", { provider: engineLabel(engine) })}
          </p>
        ) : (
          <p className="field-hint">{t("settings.sttEngineLocalHint")}</p>
        )}
      </div>

      {isCloudEngine(engine) ? (
        <div className={`field${ring(xai ? "xaiApiKey" : "elevenlabsApiKey")}`}>
          <label className="field-label" htmlFor="sttKey">
            {xai ? t("settings.xaiKey") : t("settings.elevenlabsKey")}
          </label>
          <div className="input-with-button">
            <input
              id="sttKey"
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
              disabled={!sttKey(config) || verifying}
              onClick={() => void verify()}
              title={t("settings.verifyTitle")}
            >
              {verifying ? <Loader2 size={16} className="icon spin" aria-hidden /> : null}
              {verifying ? t("settings.verifying") : t("settings.verify")}
            </button>
          </div>
          {verifyMsg ? (
            <p className={`field-hint${verifyOk === false ? " field-hint-warn" : ""}`}>
              {verifyMsg}
            </p>
          ) : !sttKey(config) ? (
            <p className="field-hint field-hint-warn">{t("settings.sttNeedKey")}</p>
          ) : (
            <p className="field-hint">
              {reusesSummaryKey ? t("settings.xaiKeyReuseHint") : t("settings.sttKeyShared")}
            </p>
          )}
          <KeyStorageHint storage={keyStorage} />
          <KeyLink
            url={TTS_KEY_URLS[xai ? "xai" : "elevenlabs"]}
            label={t("settings.getKey", { provider: xai ? "xAI" : "ElevenLabs" })}
          />
        </div>
      ) : null}
    </div>
  );
}
