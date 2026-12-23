import { Download, Play, TriangleAlert, X } from "lucide-react";
import { useT } from "../i18n/I18nProvider";
import { failureAdvice, providerLabel } from "../lib/tts";
import type { TtsProvider, VoiceCompletePayload } from "../types";

interface Props {
  run: VoiceCompletePayload;
  provider: TtsProvider;
  canContinue: boolean;
  exporting: boolean;
  onContinue: () => void;
  onExport: () => void;
  onDismiss: () => void;
}

/**
 * A narration that did not finish: why, what to do, and what is already there.
 * The status line shows one message at a time, so a run that stopped on a
 * used-up key looked as if it had simply produced no file.
 */
export function VoiceUnfinished({
  run,
  provider,
  canContinue,
  exporting,
  onContinue,
  onExport,
  onDismiss,
}: Props) {
  const { t } = useT();
  const advice = run.cancelled ? null : failureAdvice(run.reason);
  const done = run.partsDone ?? 0;

  return (
    <section
      className={`voice-unfinished${run.cancelled ? "" : " is-error"}`}
      role={run.cancelled ? "status" : "alert"}
    >
      <div className="voice-unfinished-head">
        <TriangleAlert size={16} aria-hidden />
        <strong>{t(run.cancelled ? "voice.unfinishedCancelled" : "voice.unfinishedFailed")}</strong>
        <button
          type="button"
          className="icon-btn"
          title={t("errors.dismiss")}
          aria-label={t("errors.dismiss")}
          onClick={onDismiss}
        >
          <X size={16} aria-hidden />
        </button>
      </div>
      {advice ? <p>{t(advice, { provider: providerLabel(provider) })}</p> : null}
      {!run.cancelled && run.error ? <p className="voice-unfinished-raw mono">{run.error}</p> : null}
      {done > 0 ? <p>{t("voice.partsKept", { done, total: run.partsTotal ?? done })}</p> : null}
      <div className="voice-unfinished-actions">
        <button type="button" className="btn-secondary btn-sm" disabled={!canContinue} onClick={onContinue}>
          <Play size={16} aria-hidden />
          <span>{t(done > 0 ? "voice.continue" : "voice.retry")}</span>
        </button>
        {done > 0 ? (
          <button type="button" className="btn-secondary btn-sm" disabled={exporting} onClick={onExport}>
            <Download size={16} aria-hidden />
            <span>{t("voice.savePartial")}</span>
          </button>
        ) : null}
      </div>
    </section>
  );
}
