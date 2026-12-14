import { Check, CircleStop, FileAudio2, ListX, Play, Rss } from "lucide-react";
import { useT } from "../i18n/I18nProvider";
import type { MessageKey } from "../i18n";
import type { QueueCounts } from "../lib/jobs";
import { summaryWouldRun } from "../lib/llmProviders";
import type { AppConfig } from "../types";

export type OutputToggle =
  | "includeMeta"
  | "includeSummary"
  | "includeTranscript"
  | "diarizationEnabled";

interface Props {
  config: AppConfig;
  storeReady: boolean;
  processing: boolean;
  dictating: boolean;
  cancelling: boolean;
  counts: QueueCounts;
  selectedCount: number;
  outputInvalid: boolean;
  onPickFiles: () => void;
  onOpenPodcast: () => void;
  onRemoveSelected: () => void;
  onStart: () => void;
  onCancel: () => void;
  onToggleOutput: (key: OutputToggle) => void;
  onToggleDeleteSource: () => void;
  onOpenSettings: () => void;
}

const OUTPUT_CHIPS: Array<{ key: OutputToggle; label: MessageKey }> = [
  { key: "includeMeta", label: "toolbar.metadata" },
  { key: "includeSummary", label: "toolbar.summary" },
  { key: "includeTranscript", label: "toolbar.transcript" },
  { key: "diarizationEnabled", label: "toolbar.speakers" },
];

/**
 * Title, counts and the one primary action, then what the Markdown will hold
 * as labelled chips. The chips used to be bare icons at the far end of an
 * overloaded bar; spelled out, they say what they switch.
 */
export function QueueHeader({
  config,
  storeReady,
  processing,
  dictating,
  cancelling,
  counts,
  selectedCount,
  outputInvalid,
  onPickFiles,
  onOpenPodcast,
  onRemoveSelected,
  onStart,
  onCancel,
  onToggleOutput,
  onToggleDeleteSource,
  onOpenSettings,
}: Props) {
  const { t, tn } = useT();
  const summaryRuns = summaryWouldRun(config);
  const suffix = selectedCount > 0 ? ` (${selectedCount})` : "";

  const sub: string[] = [];
  if (counts.waiting > 0) sub.push(t("status.counts", { waiting: counts.waiting }));
  if (counts.running > 0) sub.push(t("page.running", { running: counts.running }));
  if (counts.done > 0) sub.push(t("status.countsDone", { done: counts.done }));
  if (counts.failed > 0) sub.push(t("status.countsFailed", { failed: counts.failed }));

  return (
    <div className="page-head-wrap">
      <header className="page-head">
        <div className="page-head-text">
          <h1>{t("nav.transcribe")}</h1>
          <p>{sub.length > 0 ? sub.join(t("status.countsSep")) : t("status.nothing")}</p>
        </div>
        <div className="page-head-actions">
          {selectedCount > 0 ? (
            <button
              type="button"
              className="btn-secondary btn-lg"
              disabled={processing}
              onClick={onRemoveSelected}
              title={t("toolbar.removeTitle")}
            >
              <ListX size={16} aria-hidden />
              <span>
                {t("toolbar.remove")}
                {suffix}
              </span>
            </button>
          ) : null}
          <button
            type="button"
            className="btn-secondary btn-lg"
            onClick={onPickFiles}
            title={processing ? t("toolbar.filesTitleRunning") : t("toolbar.filesTitle")}
          >
            <FileAudio2 size={16} aria-hidden />
            <span>{t("toolbar.files")}</span>
          </button>
          <button
            type="button"
            className="btn-secondary btn-lg"
            onClick={onOpenPodcast}
            title={processing ? t("toolbar.podcastTitleRunning") : t("toolbar.podcastTitle")}
          >
            <Rss size={16} aria-hidden />
            <span>{t("toolbar.podcast")}</span>
          </button>
          {processing ? (
            <button
              type="button"
              className="btn-danger btn-lg"
              title={t("toolbar.cancelTitle")}
              disabled={cancelling}
              onClick={onCancel}
            >
              <CircleStop size={16} aria-hidden />
              <span>{cancelling ? t("status.cancelling") : t("common.cancel")}</span>
            </button>
          ) : (
            <button
              type="button"
              className="btn-primary btn-lg"
              disabled={dictating || counts.total === 0 || outputInvalid}
              onClick={onStart}
              title={
                outputInvalid
                  ? t("toolbar.startTitleInvalid")
                  : selectedCount > 0
                    ? tn(
                        "toolbar.startTitleSelectedOne",
                        "toolbar.startTitleSelectedMany",
                        selectedCount,
                      )
                    : t("toolbar.startTitleAll")
              }
            >
              <Play size={16} aria-hidden />
              <span>
                {t("toolbar.start")}
                {suffix}
              </span>
            </button>
          )}
        </div>
      </header>

      <div className="chip-row" role="group" aria-label={t("page.output")}>
        <span className="chip-row-label">{t("page.output")}</span>
        {OUTPUT_CHIPS.map(({ key, label }) => {
          const on = config[key];
          const name = t(label);
          const title =
            key === "includeSummary" && on && !summaryRuns
              ? t("toolbar.summaryNoKey")
              : t("toolbar.toggleState", {
                  name,
                  state: on ? t("common.on") : t("common.off"),
                });
          return (
            <button
              key={key}
              type="button"
              className={`chip${on ? " is-on" : ""}`}
              aria-pressed={on}
              title={title}
              disabled={!storeReady || processing}
              onClick={() => onToggleOutput(key)}
            >
              {on ? <Check size={16} aria-hidden /> : null}
              {name}
            </button>
          );
        })}
        <span className="chip-row-sep" aria-hidden />
        <button
          type="button"
          className={`chip${config.deleteSourceAfterSuccess ? " is-danger" : ""}`}
          aria-pressed={config.deleteSourceAfterSuccess}
          title={t("toolbar.deleteAudioState", {
            state: config.deleteSourceAfterSuccess ? t("common.on") : t("common.off"),
          })}
          disabled={!storeReady}
          onClick={onToggleDeleteSource}
        >
          {config.deleteSourceAfterSuccess ? <Check size={16} aria-hidden /> : null}
          {t("toolbar.deleteAudioAfter")}
        </button>
      </div>
      {config.includeSummary && !summaryRuns ? (
        <div className={`notice-inline${outputInvalid ? " is-warn" : ""}`} role="status">
          <span>
            {outputInvalid ? t("page.summaryNeedsKeyOnly") : t("page.summaryNeedsKey")}
          </span>
          <button type="button" className="btn-secondary btn-sm" onClick={onOpenSettings}>
            {t("toolbar.settings")}
          </button>
        </div>
      ) : null}
    </div>
  );
}
