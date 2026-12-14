import { useT } from "../i18n/I18nProvider";
import type { MessageKey } from "../i18n";
import { detailsForRow, jobPercent } from "../lib/jobs";
import type { JobRow } from "../types";

interface Props {
  jobs: JobRow[];
}

const STAGE_LABEL: Record<string, MessageKey> = {
  download: "stage.download",
  whisper: "active.transcription",
  diarize: "stage.diarize",
  llm: "toolbar.summary",
};

/**
 * The entries the backend is working on, as cards above the queue.
 *
 * There are up to **three**: download, Whisper and the summary each work on
 * their own file, so while file *n* is summarised, *n+1* is transcribed and
 * *n+2* downloaded. A single "current job" would be wrong.
 *
 * Only `download` and `whisper` report a percentage; the other stages get a
 * moving indeterminate bar rather than a fabricated number.
 */
export function ActiveJobs({ jobs }: Props) {
  const { t } = useT();
  if (jobs.length === 0) return null;

  return (
    <section
      className={`job-cards job-cards-${jobs.length}`}
      aria-label={t("active.title")}
    >
      {jobs.map((job) => {
        const pct = jobPercent(job);
        const label = t(STAGE_LABEL[job.stage] ?? "active.title");
        return (
          <div className={`job-card stage-${job.stage}`} key={job.path}>
            <div className="job-card-stage">
              <span className="job-card-dot" aria-hidden />
              {pct != null && pct > 0 ? `${label} · ${pct} %` : label}
            </div>
            <div className="job-card-name" title={job.displayName}>
              {job.displayName}
            </div>
            {pct == null ? (
              <div className="job-card-track is-indeterminate" aria-hidden>
                <div className="job-card-bar" />
              </div>
            ) : (
              <div
                className="job-card-track"
                role="progressbar"
                aria-valuemin={0}
                aria-valuemax={100}
                aria-valuenow={pct}
                aria-label={job.displayName}
              >
                <div className="job-card-bar" style={{ width: `${Math.min(100, pct)}%` }} />
              </div>
            )}
            <div className="job-card-detail">{detailsForRow(job, t)}</div>
          </div>
        );
      })}
    </section>
  );
}
