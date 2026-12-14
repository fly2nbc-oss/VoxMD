import { AudioLines, FileText, Mic, Settings, Volume2 } from "lucide-react";
import { useT } from "../i18n/I18nProvider";
import type { MessageKey } from "../i18n";
import { engineLabel, isCloudEngine } from "../lib/cloudStt";
import { LLM_PROVIDER_PRESETS, summaryWouldRun } from "../lib/llmProviders";
import type { AppConfig, AppMode } from "../types";

interface Props {
  config: AppConfig;
  mode: AppMode;
  processing: boolean;
  dictating: boolean;
  voicing: boolean;
  /** Entries in the transcription queue that are not finished yet. */
  queueOpen: number;
  gpuActive: boolean;
  onModeChange: (mode: AppMode) => void;
  onOpenSettings: () => void;
}

interface ModeEntry {
  mode: AppMode;
  icon: typeof FileText;
  label: MessageKey;
  shortcut: string;
}

const MODES: ModeEntry[] = [
  { mode: "queue", icon: FileText, label: "nav.transcribe", shortcut: "Ctrl+1" },
  { mode: "dictation", icon: Mic, label: "nav.dictation", shortcut: "Ctrl+2" },
  { mode: "voice", icon: Volume2, label: "nav.voice", shortcut: "Ctrl+3" },
];

/**
 * The three modes as equal places, each with its own colour (blue, orange,
 * violet). The colour sits on the icon tile only; the active row itself uses
 * the neutral selected surface, so colour still marks *which* mode, not state.
 */
export function ModeNav({
  config,
  mode,
  processing,
  dictating,
  voicing,
  queueOpen,
  gpuActive,
  onModeChange,
  onOpenSettings,
}: Props) {
  const { t } = useT();
  const cloud = isCloudEngine(config.transcriptionEngine);
  const provider =
    LLM_PROVIDER_PRESETS.find((p) => p.id === config.llmProvider)?.label ?? config.llmProvider;

  const blockedReason = (m: AppMode): string | null => {
    if (m === "dictation" && processing) return t("toolbar.dictationBlocked");
    if (m !== "dictation" && dictating) return t("toolbar.queueBlocked");
    return null;
  };

  return (
    <nav className="mode-nav" aria-label={t("toolbar.appMode")}>
      <div className="mode-nav-brand">
        <span className="mode-nav-logo" aria-hidden>
          <AudioLines size={20} />
        </span>
        <span className="mode-nav-name">VoxMD</span>
      </div>

      <div className="mode-nav-label">{t("nav.modes")}</div>
      {MODES.map(({ mode: m, icon: Icon, label, shortcut }) => {
        const active = mode === m;
        const blocked = blockedReason(m);
        const busy =
          (m === "queue" && processing) ||
          (m === "dictation" && dictating) ||
          (m === "voice" && voicing);
        return (
          <button
            key={m}
            type="button"
            className={`mode-nav-item mode-${m}${active ? " is-active" : ""}`}
            aria-current={active ? "page" : undefined}
            disabled={!!blocked && !active}
            title={blocked ?? `${t(label)} (${shortcut})`}
            onClick={() => onModeChange(m)}
          >
            <span className="mode-nav-tile" aria-hidden>
              <Icon size={16} />
            </span>
            <span className="mode-nav-text">{t(label)}</span>
            {busy ? (
              <span className="mode-nav-busy" title={t("status.running")}>
                <span className="visually-hidden">{t("status.running")}</span>
              </span>
            ) : m === "queue" && queueOpen > 0 ? (
              <span className="mode-nav-count">{queueOpen}</span>
            ) : null}
          </button>
        );
      })}

      <div className="mode-nav-spacer" />

      <div className="mode-nav-status">
        <strong>
          {cloud
            ? engineLabel(config.transcriptionEngine)
            : t("nav.whisper", { model: modelName(config.whisperModel) })}
        </strong>
        <span>
          {cloud ? t("nav.cloud") : gpuActive ? t("nav.gpu") : t("nav.cpu")}
          {" · "}
          {summaryWouldRun(config) ? provider : t("nav.summaryOff")}
        </span>
      </div>

      <button
        type="button"
        className="mode-nav-item mode-nav-settings"
        title={t("toolbar.settingsTitle")}
        onClick={onOpenSettings}
      >
        <Settings size={20} aria-hidden />
        <span className="mode-nav-text">{t("toolbar.settings")}</span>
      </button>
    </nav>
  );
}

/** A preset name as is; a custom model path reduced to its file name. */
function modelName(model: string): string {
  const parts = model.split(/[\\/]/);
  return parts[parts.length - 1] || model;
}
