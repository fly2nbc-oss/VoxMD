import { invoke } from "@tauri-apps/api/core";
import { Loader2 } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { useT } from "../i18n/I18nProvider";
import { toMsg } from "../lib/jobs";
import { ELEVENLABS_MODELS, pricePerMillion, TTS_KEY_URLS, ttsKey } from "../lib/tts";
import { newestModels } from "../lib/modelVersions";
import type { KeyStorage } from "../lib/secrets";
import { KeyLink } from "./KeyLink";
import { KeyStorageHint } from "./KeyStorageHint";
import type { AppConfig, TtsProvider } from "../types";

interface Props {
  config: AppConfig;
  ring: (id: string) => string;
  set: <K extends keyof AppConfig>(key: K, value: AppConfig[K]) => void;
  keyStorage: KeyStorage;
}

/** Settings ▸ Narrate: provider, its key with a check, and the model. */
export function NarrationSettings({ config, ring, set, keyStorage }: Props) {
  const { t } = useT();
  const [fetchedModels, setFetchedModels] = useState<Array<{ id: string; name: string }>>([]);
  const elevenKey = config.elevenlabsApiKey.trim();
  // The account's own model list, newest version per family; the built-in
  // list stays as the fallback without a key or network.
  useEffect(() => {
    if (!elevenKey || config.ttsProvider === "xai") return;
    let cancelled = false;
    const timer = window.setTimeout(() => {
      void invoke<Array<{ id: string; name: string }>>("tts_list_models", { config })
        .then((m) => {
          if (!cancelled) setFetchedModels(m);
        })
        .catch(() => {
          if (!cancelled) setFetchedModels([]);
        });
    }, 600);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
    // Refetch only when the key or provider changes, not on every edit.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [elevenKey, config.ttsProvider]);
  const modelChoices = useMemo(() => {
    if (fetchedModels.length === 0) return ELEVENLABS_MODELS;
    const keep = new Set(newestModels(fetchedModels.map((m) => m.id)));
    return fetchedModels.filter((m) => keep.has(m.id)).map((m) => ({ id: m.id, label: m.name }));
  }, [fetchedModels]);
  const [verifying, setVerifying] = useState(false);
  const [verifyMsg, setVerifyMsg] = useState("");
  const [verifyOk, setVerifyOk] = useState<boolean | null>(null);
  const xai = config.ttsProvider === "xai";
  const reusesSummaryKey = xai && !config.xaiApiKey.trim() && config.llmProvider === "xai";

  const verify = async () => {
    setVerifying(true);
    setVerifyMsg("");
    try {
      const msg = await invoke<string>("tts_verify_key", { config });
      setVerifyOk(true);
      setVerifyMsg(msg);
    } catch (e) {
      setVerifyOk(false);
      setVerifyMsg(toMsg(e));
    } finally {
      setVerifying(false);
    }
  };

  const chooseProvider = (p: TtsProvider) => {
    setVerifyMsg("");
    setVerifyOk(null);
    set("ttsProvider", p);
  };

  return (
    <>
      <p className="field-hint settings-intro">{t("settings.narrateIntro")}</p>

      <div className={`field settings-narrow${ring("ttsProvider")}`}>
        <span className="field-label">{t("settings.ttsProvider")}</span>
        <div className="segmented" role="radiogroup" aria-label={t("settings.ttsProvider")}>
          {(["elevenlabs", "xai"] as const).map((p) => (
            <button
              key={p}
              type="button"
              role="radio"
              aria-checked={config.ttsProvider === p}
              className={`segmented-btn${config.ttsProvider === p ? " is-active" : ""}`}
              onClick={() => chooseProvider(p)}
            >
              {p === "xai" ? "xAI Grok" : "ElevenLabs"}
            </button>
          ))}
        </div>
        <p className="field-hint">
          {t("settings.ttsPrice", { price: pricePerMillion(config) })}
        </p>
      </div>

      <div className={`field settings-narrow${ring(xai ? "xaiApiKey" : "elevenlabsApiKey")}`}>
        <label className="field-label" htmlFor="ttsKey">
          {xai ? t("settings.xaiKey") : t("settings.elevenlabsKey")}
        </label>
        <div className="input-with-button">
          <input
            id="ttsKey"
            className="input"
            type="password"
            autoComplete="off"
            placeholder={reusesSummaryKey ? t("settings.xaiKeyReuse") : ""}
            value={xai ? config.xaiApiKey : config.elevenlabsApiKey}
            onChange={(e) => {
              setVerifyMsg("");
              set(xai ? "xaiApiKey" : "elevenlabsApiKey", e.target.value);
            }}
          />
          <button
            type="button"
            className="btn-secondary btn-sm nowrap"
            disabled={!ttsKey(config) || verifying}
            onClick={() => void verify()}
            title={t("settings.verifyTitle")}
          >
            {verifying ? <Loader2 size={16} className="icon spin" aria-hidden /> : null}
            {verifying ? t("settings.verifying") : t("settings.verify")}
          </button>
        </div>
        {verifyMsg ? (
          <p className={`field-hint${verifyOk === false ? " field-hint-warn" : ""}`}>{verifyMsg}</p>
        ) : (
          <p className="field-hint">
            {reusesSummaryKey ? t("settings.xaiKeyReuseHint") : t("settings.ttsKeyHint")}
          </p>
        )}
        <KeyStorageHint storage={keyStorage} />
        <KeyLink
          url={TTS_KEY_URLS[xai ? "xai" : "elevenlabs"]}
          label={t("settings.getKey", { provider: xai ? "xAI" : "ElevenLabs" })}
        />
      </div>

      {xai ? null : (
        <div className={`field settings-narrow${ring("elevenlabsModel")}`}>
          <label className="field-label" htmlFor="elevenModel">
            {t("settings.elevenlabsModel")}
          </label>
          <select
            id="elevenModel"
            className="input"
            value={config.elevenlabsModel}
            onChange={(e) => set("elevenlabsModel", e.target.value)}
          >
            {modelChoices.map((m) => (
              <option key={m.id} value={m.id}>
                {m.label}
              </option>
            ))}
            {modelChoices.some((m) => m.id === config.elevenlabsModel) ? null : (
              <option value={config.elevenlabsModel}>{config.elevenlabsModel}</option>
            )}
          </select>
          <p className="field-hint">{t("settings.elevenlabsModelHint")}</p>
        </div>
      )}

      <p className="field-hint field-hint-warn">{t("settings.narratePrivacy")}</p>
    </>
  );
}
