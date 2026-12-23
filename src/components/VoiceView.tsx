import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import {
  Check,
  ChevronLeft,
  ChevronRight,
  CircleStop,
  FileText,
  FolderOpen,
  Loader2,
  Play,
  Save,
  Sparkles,
  SplitSquareVertical,
  Square,
  Volume2,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import type { VoiceEvents } from "../hooks/useVoiceEvents";
import type { MessageKey } from "../i18n";
import { useT } from "../i18n/I18nProvider";
import { toMsg } from "../lib/jobs";
import { summaryWouldRun } from "../lib/llmProviders";
import {
  estimateUsd,
  forProvider,
  formatUsd,
  providerLabel,
  scriptChars,
  SEGMENTS_PER_PAGE,
  ttsKey,
} from "../lib/tts";
import { VoiceUnfinished } from "./VoiceUnfinished";
import type { AppConfig, OpenedText, TtsVoice, VoiceScript, VoiceSegment } from "../types";

/** What the view is working on; kept in `App` so a mode switch does not lose it. */
export interface VoiceDoc {
  opened: OpenedText;
  script: VoiceScript | null;
  dirty: boolean;
}

interface Props {
  config: AppConfig;
  storeReady: boolean;
  doc: VoiceDoc | null;
  onDocChange: (doc: VoiceDoc | null) => void;
  events: VoiceEvents;
  onStatus: (msg: string) => void;
  onOpenResult: (path: string) => void;
  onRevealResult: (path: string) => void;
  onOpenSettings: () => void;
}

const TEXT_EXTENSIONS = ["md", "txt", "markdown"];

/**
 * Mode 3: a text or transcript becomes audio.
 *
 * Two steps, so the expensive one can be checked first: the directions (who
 * speaks what, how) are made and saved next to the text, can be edited, and
 * only then are spoken. The cost estimate stands next to the button that
 * spends the money.
 */
export function VoiceView({
  config,
  storeReady,
  doc,
  onDocChange,
  events,
  onStatus,
  onOpenResult,
  onRevealResult,
  onOpenSettings,
}: Props) {
  const { t, lang: locale } = useT();
  // Voices are fetched per provider + key; `forKey` tells a stale answer from the current one.
  const [voiceList, setVoiceList] = useState<{ forKey: string; voices: TtsVoice[]; error: string }>({
    forKey: "",
    voices: [],
    error: "",
  });
  const [analyzing, setAnalyzing] = useState(false);
  const [page, setPage] = useState(0);
  const [previewing, setPreviewing] = useState<string | null>(null);
  const audioRef = useRef<HTMLAudioElement | null>(null);
  const urlRef = useRef<string | null>(null);

  const hasKey = ttsKey(config) !== "";
  const llmReady = summaryWouldRun({ ...config, includeSummary: true });
  const script = doc?.script ?? null;
  const running = events.running;

  // Voices of the configured provider; reloaded when provider or key change.
  const voiceKey = hasKey ? `${config.ttsProvider}:${ttsKey(config)}` : "";
  useEffect(() => {
    if (!storeReady || !voiceKey) return;
    let cancelled = false;
    void invoke<TtsVoice[]>("tts_list_voices", { config })
      .then((voices) => {
        if (!cancelled) setVoiceList({ forKey: voiceKey, voices, error: "" });
      })
      .catch((e) => {
        if (!cancelled) setVoiceList({ forKey: voiceKey, voices: [], error: toMsg(e) });
      });
    return () => {
      cancelled = true;
    };
    // Only the fields that change the answer; the whole config would refetch on every keystroke.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [storeReady, voiceKey]);
  const current = voiceKey !== "" && voiceList.forKey === voiceKey;
  const voices = current ? voiceList.voices : [];
  const voicesError = current ? voiceList.error : "";
  const voicesLoading = voiceKey !== "" && !current;

  const [exporting, setExporting] = useState(false);

  // Voice ids belong to one provider: switching provider clears them.
  useEffect(() => {
    const current = doc?.script;
    if (!doc || !current?.provider || current.provider === config.ttsProvider) return;
    onDocChange({ ...doc, script: forProvider(current, config.ttsProvider), dirty: true });
  }, [config.ttsProvider, doc, onDocChange]);

  useEffect(
    () => () => {
      audioRef.current?.pause();
      if (urlRef.current) URL.revokeObjectURL(urlRef.current);
    },
    [],
  );

  // A finished run: say where the file is.
  const lastSeq = useRef(events.result?.seq ?? 0);
  useEffect(() => {
    const r = events.result;
    if (!r || r.seq === lastSeq.current) return;
    lastSeq.current = r.seq;
    if (r.outputPath) {
      onStatus(t("voice.saved", { path: r.outputPath }));
      if (doc?.script) {
        onDocChange({
          ...doc,
          script: { ...doc.script, outputFile: r.outputPath },
        });
      }
    } else if (r.cancelled) {
      onStatus(t("voice.cancelled"));
    } else if (r.error) {
      onStatus(t("voice.unfinishedFailed"));
    }
  }, [events.result, doc, onDocChange, onStatus, t]);

  const chars = script ? scriptChars(script) : (doc?.opened.chars ?? 0);
  const cost = estimateUsd(chars, config);

  const missingVoice = useMemo(() => {
    if (!script) return true;
    if (script.voiceMode === "single") return !script.singleVoiceId;
    const used = new Set(script.segments.map((s) => s.speaker));
    return script.speakers.some((s) => used.has(s.id) && !s.voiceId);
  }, [script]);

  const pickText = async () => {
    try {
      const sel = await open({
        title: t("voice.pickTitle"),
        multiple: false,
        filters: [{ name: "Text", extensions: TEXT_EXTENSIONS }],
      });
      if (typeof sel !== "string" || !sel) return;
      const opened = await invoke<OpenedText>("voice_open_text", { path: sel });
      onDocChange({
        opened,
        script: opened.script ? forProvider(opened.script, config.ttsProvider) : null,
        dirty: false,
      });
      setPage(0);
      onStatus(
        opened.script
          ? t("voice.scriptLoaded", { path: opened.scriptPath })
          : t("voice.opened", { chars: opened.chars }),
      );
    } catch (e) {
      onStatus(toMsg(e));
    }
  };

  const analyze = async (useLlm: boolean) => {
    if (!doc) return;
    setAnalyzing(true);
    try {
      const made = await invoke<VoiceScript>("voice_build_script", {
        config,
        text: doc.opened.text,
        path: doc.opened.path,
        useLlm,
      });
      const next = forProvider(
        { ...made, outputFile: doc.script?.outputFile ?? null },
        config.ttsProvider,
      );
      await invoke("voice_save_script", { path: doc.opened.path, script: next });
      onDocChange({ ...doc, script: next, dirty: false });
      setPage(0);
      const made_ = t("voice.scriptMade", { segments: next.segments.length, speakers: next.speakers.length });
      onStatus(next.plainParts ? `${made_} ${t("voice.plainParts", { n: next.plainParts })}` : made_);
    } catch (e) {
      const msg = toMsg(e);
      onStatus(msg === "Cancelled." ? t("voice.directionsCancelled") : msg);
    } finally {
      setAnalyzing(false);
      events.setProgress(null);
    }
  };

  const save = async () => {
    if (!doc?.script) return;
    try {
      const path = await invoke<string>("voice_save_script", {
        path: doc.opened.path,
        script: doc.script,
      });
      onDocChange({ ...doc, dirty: false });
      onStatus(t("voice.scriptSaved", { path }));
    } catch (e) {
      onStatus(toMsg(e));
    }
  };

  const updateScript = (patch: Partial<VoiceScript>) => {
    if (!doc?.script) return;
    onDocChange({ ...doc, script: { ...doc.script, ...patch }, dirty: true });
  };

  const updateSegment = (index: number, patch: Partial<VoiceSegment>) => {
    if (!script) return;
    const segments = script.segments.map((s, i) => (i === index ? { ...s, ...patch } : s));
    updateScript({ segments });
  };

  const chooseVoice = (speakerId: string | null, voiceId: string) => {
    if (!script) return;
    const voice = voices.find((v) => v.id === voiceId);
    if (speakerId == null) {
      updateScript({ singleVoiceId: voiceId || null, singleVoiceName: voice?.name ?? null });
      return;
    }
    updateScript({
      speakers: script.speakers.map((s) =>
        s.id === speakerId ? { ...s, voiceId: voiceId || null, voiceName: voice?.name ?? null } : s,
      ),
    });
  };

  const preview = async (voiceId: string | null | undefined) => {
    if (!voiceId) return;
    if (previewing === voiceId) {
      audioRef.current?.pause();
      setPreviewing(null);
      return;
    }
    const voice = voices.find((v) => v.id === voiceId);
    setPreviewing(voiceId);
    try {
      const buf = await invoke<ArrayBuffer>("tts_preview", {
        config,
        voiceId,
        previewUrl: voice?.previewUrl ?? null,
        language: script?.language ?? "auto",
        sampleText: t("voice.sampleText"),
      });
      audioRef.current?.pause();
      if (urlRef.current) URL.revokeObjectURL(urlRef.current);
      const url = URL.createObjectURL(new Blob([buf], { type: "audio/mpeg" }));
      urlRef.current = url;
      const audio = new Audio(url);
      audioRef.current = audio;
      audio.onended = () => setPreviewing(null);
      await audio.play();
    } catch (e) {
      setPreviewing(null);
      onStatus(toMsg(e));
    }
  };

  const start = async () => {
    if (!doc?.script) return;
    try {
      // Saved first: the directions are the record of what was spoken.
      await invoke("voice_save_script", { path: doc.opened.path, script: doc.script });
      onDocChange({ ...doc, dirty: false });
      events.setUnfinished(null);
      events.setProgress({ stage: "speak", done: 0, total: chars, message: "" });
      events.setRunning(true);
      await invoke("start_voicing", { config, path: doc.opened.path, script: doc.script });
    } catch (e) {
      events.setRunning(false);
      events.setProgress(null);
      onStatus(toMsg(e));
    }
  };

  const exportParts = async () => {
    if (!doc?.script) return;
    setExporting(true);
    try {
      const path = await invoke<string>("voice_export_parts", {
        config,
        path: doc.opened.path,
        script: doc.script,
      });
      onStatus(t("voice.partialSaved", { path }));
      onRevealResult(path);
    } catch (e) {
      onStatus(toMsg(e));
    } finally {
      setExporting(false);
    }
  };

  const cancel = () => {
    void invoke("cancel_voicing").catch((e) => onStatus(toMsg(e)));
  };

  const cancelAnalyze = () => {
    void invoke("cancel_voice_script").catch((e) => onStatus(toMsg(e)));
  };

  const formatEta = (s: number | null | undefined): string => {
    if (s == null) return "";
    if (s < 60) return t("voice.etaUnderMinute");
    const min = Math.round(s / 60);
    return min < 60
      ? t("voice.etaMinutes", { n: min })
      : t("voice.etaHours", { h: Math.floor(min / 60), m: min % 60 });
  };

  const progress = events.progress;
  const pageCount = script ? Math.max(1, Math.ceil(script.segments.length / SEGMENTS_PER_PAGE)) : 1;
  const currentPage = Math.min(page, pageCount - 1);
  const pageStart = currentPage * SEGMENTS_PER_PAGE;
  const pct =
    progress && progress.total > 0 ? Math.min(100, (progress.done / progress.total) * 100) : 0;
  const resultPath = events.result?.outputPath ?? script?.outputFile ?? null;

  // Where the user stands: speakers and voices only exist once the directions
  // are made, which is not obvious from the empty page alone.
  const steps: Array<{ label: MessageKey; done: boolean }> = [
    { label: "voice.stepText", done: !!doc },
    { label: "voice.stepDirections", done: !!script },
    { label: "voice.stepVoices", done: !!script && !missingVoice },
    { label: "voice.stepNarrate", done: !!resultPath && !running },
  ];
  const unfinished =
    !running && events.unfinished?.textPath === doc?.opened.path ? events.unfinished : null;
  const currentStep = steps.findIndex((s) => !s.done);

  const voiceSelect = (value: string | null | undefined, onChange: (id: string) => void, label: string) => (
    <div className="voice-pick">
      <select
        className="input"
        value={value ?? ""}
        disabled={running || voices.length === 0}
        aria-label={label}
        onChange={(e) => onChange(e.target.value)}
      >
        <option value="">{voicesLoading ? t("common.loading") : t("voice.chooseVoice")}</option>
        {voices.map((v) => (
          <option key={v.id} value={v.id} title={v.description ?? undefined}>
            {v.name}
            {v.description ? ` · ${v.description}` : ""}
          </option>
        ))}
        {value && !voices.some((v) => v.id === value) ? <option value={value}>{value}</option> : null}
      </select>
      <button
        type="button"
        className="icon-btn"
        disabled={!value}
        title={t("voice.preview")}
        aria-label={t("voice.preview")}
        onClick={() => void preview(value)}
      >
        {previewing === value ? <Square size={16} aria-hidden /> : <Volume2 size={16} aria-hidden />}
      </button>
    </div>
  );

  return (
    <div className="voice">
      <header className="page-head">
        <div className="page-head-text">
          <h1>{t("nav.voice")}</h1>
          <p>
            {doc
              ? t("voice.sub", { title: doc.opened.title, chars: doc.opened.chars.toLocaleString(locale) })
              : t("voice.subEmpty")}
          </p>
        </div>
        <div className="page-head-actions">
          <button
            type="button"
            className="btn-secondary btn-lg"
            disabled={running || analyzing}
            onClick={() => void pickText()}
          >
            <FileText size={16} aria-hidden />
            <span>{doc ? t("voice.otherText") : t("voice.pickText")}</span>
          </button>
          {script && doc?.dirty ? (
            <button type="button" className="btn-secondary btn-lg" onClick={() => void save()} disabled={running}>
              <Save size={16} aria-hidden />
              <span>{t("common.save")}</span>
            </button>
          ) : null}
          {running ? (
            <button type="button" className="btn-danger btn-lg" onClick={cancel}>
              <CircleStop size={16} aria-hidden />
              <span>{t("common.cancel")}</span>
            </button>
          ) : (
            <button
              type="button"
              className="btn-primary btn-lg btn-voice"
              disabled={!script || !hasKey || missingVoice || analyzing}
              title={
                !hasKey
                  ? t("voice.needKey")
                  : missingVoice
                    ? t("voice.needVoices")
                    : t("voice.startTitle", { cost: formatUsd(cost, locale) })
              }
              onClick={() => void start()}
            >
              <Play size={16} aria-hidden />
              <span>{t("voice.start")}</span>
            </button>
          )}
        </div>
      </header>

      <ol className="voice-steps" aria-label={t("voice.stepsLabel")}>
        {steps.map((step, i) => (
          <li
            key={step.label}
            className={`voice-step${step.done ? " is-done" : ""}${i === currentStep ? " is-current" : ""}`}
            aria-current={i === currentStep ? "step" : undefined}
          >
            <span className="voice-step-num" aria-hidden>
              {step.done ? <Check size={16} /> : i + 1}
            </span>
            <span>{t(step.label)}</span>
          </li>
        ))}
      </ol>

      {unfinished && script ? (
        <VoiceUnfinished
          run={unfinished}
          provider={config.ttsProvider}
          canContinue={hasKey && !missingVoice && !analyzing}
          exporting={exporting}
          onContinue={() => void start()}
          onExport={() => void exportParts()}
          onDismiss={() => events.setUnfinished(null)}
        />
      ) : null}

      {!hasKey ? (
        <div className="notice-inline">
          <span>{t("voice.needKeyLong", { provider: providerLabel(config.ttsProvider) })}</span>
          <button type="button" className="btn-secondary btn-sm" onClick={onOpenSettings}>
            {t("toolbar.settings")}
          </button>
        </div>
      ) : voicesError ? (
        <div className="notice-inline is-warn">{voicesError}</div>
      ) : null}

      {!doc ? (
        <button type="button" className="voice-empty" onClick={() => void pickText()}>
          <Volume2 size={32} aria-hidden />
          <span className="queue-empty-title">{t("voice.emptyTitle")}</span>
          <span className="queue-empty-hint">{t("voice.emptyHint")}</span>
        </button>
      ) : !script ? (
        <section className="voice-card voice-start">
          <h2>{t("voice.directionsTitle")}</h2>
          <p>{t("voice.directionsIntro")}</p>
          <p>{t("voice.speakersAfter")}</p>
          <div className="page-head-actions">
            <button
              type="button"
              className="btn-primary btn-lg btn-voice"
              disabled={!llmReady || analyzing}
              title={llmReady ? undefined : t("voice.needLlm")}
              onClick={() => void analyze(true)}
            >
              {analyzing ? <Loader2 size={16} className="icon spin" aria-hidden /> : <Sparkles size={16} aria-hidden />}
              <span>{t("voice.directWithAi")}</span>
            </button>
            <button
              type="button"
              className="btn-secondary btn-lg"
              disabled={analyzing}
              onClick={() => void analyze(false)}
            >
              <SplitSquareVertical size={16} aria-hidden />
              <span>{t("voice.directPlain")}</span>
            </button>
          </div>
          {analyzing ? (
            <div className="voice-analyzing">
              <p className="field-hint">
                {progress?.stage === "analyze" ? progress.message : t("common.loading")}
                {progress?.stage === "analyze" && progress.etaS != null ? ` · ${formatEta(progress.etaS)}` : ""}
              </p>
              <button type="button" className="btn-secondary btn-sm" onClick={cancelAnalyze}>
                {t("common.cancel")}
              </button>
            </div>
          ) : !llmReady ? (
            <p className="field-hint">{t("voice.needLlm")}</p>
          ) : null}
          <p className="field-hint">
            {t("voice.estimate", {
              chars: doc.opened.chars.toLocaleString(locale),
              cost: formatUsd(cost, locale),
              provider: providerLabel(config.ttsProvider),
            })}
          </p>
        </section>
      ) : (
        <div className="voice-layout">
          <section className="voice-card voice-script" aria-label={t("voice.directionsTitle")}>
            <div className="voice-card-head">
              <h2>{t("voice.directionsTitle")}</h2>
              <span className="field-hint">
                {t("voice.scriptCount", { segments: script.segments.length })}
                {script.madeBy === "llm" ? ` · ${t("voice.byAi")}` : ""}
                {script.plainParts ? ` · ${t("voice.plainPartsShort", { n: script.plainParts })}` : ""}
              </span>
              <span className="voice-spacer" />
              {analyzing ? (
                <button type="button" className="btn-secondary btn-sm" onClick={cancelAnalyze}>
                  <Loader2 size={16} className="icon spin" aria-hidden />
                  <span>
                    {t("common.cancel")}
                    {progress?.stage === "analyze" ? ` · ${progress.message}` : ""}
                  </span>
                </button>
              ) : (
                <button
                  type="button"
                  className="btn-ghost btn-sm"
                  disabled={running || !llmReady}
                  onClick={() => void analyze(true)}
                  title={llmReady ? t("voice.redoTitle") : t("voice.needLlm")}
                >
                  <Sparkles size={16} aria-hidden />
                  <span>{t("voice.redo")}</span>
                </button>
              )}
            </div>
            <ol className="voice-segments" start={pageStart + 1}>
              {script.segments.slice(pageStart, pageStart + SEGMENTS_PER_PAGE).map((seg, k) => {
                const i = pageStart + k;
                return (
                <li key={i} className="voice-segment">
                  <div className="voice-segment-meta">
                    <select
                      className="input"
                      value={seg.speaker}
                      disabled={running}
                      aria-label={t("voice.segmentSpeaker", { n: i + 1 })}
                      onChange={(e) => updateSegment(i, { speaker: e.target.value })}
                    >
                      {script.speakers.map((s) => (
                        <option key={s.id} value={s.id}>
                          {s.name}
                        </option>
                      ))}
                    </select>
                    <input
                      className="input"
                      value={seg.tags.join(", ")}
                      disabled={running}
                      placeholder={t("voice.tagsPlaceholder")}
                      aria-label={t("voice.segmentTags", { n: i + 1 })}
                      onChange={(e) =>
                        updateSegment(i, {
                          tags: e.target.value
                            .split(",")
                            .map((x) => x.trim())
                            .filter(Boolean),
                        })
                      }
                    />
                    <label className="voice-pause">
                      <input
                        className="input"
                        type="number"
                        min={0}
                        max={10000}
                        step={100}
                        value={seg.pauseAfterMs}
                        disabled={running}
                        aria-label={t("voice.segmentPause", { n: i + 1 })}
                        onChange={(e) =>
                          updateSegment(i, { pauseAfterMs: Math.max(0, Number(e.target.value) || 0) })
                        }
                      />
                      <span>ms</span>
                    </label>
                  </div>
                  <textarea
                    className="input voice-text"
                    value={seg.text}
                    disabled={running}
                    rows={Math.min(8, Math.max(2, Math.ceil(seg.text.length / 90)))}
                    aria-label={t("voice.segmentText", { n: i + 1 })}
                    onChange={(e) => updateSegment(i, { text: e.target.value })}
                  />
                </li>
                );
              })}
            </ol>
            {pageCount > 1 ? (
              <nav className="voice-pager" aria-label={t("voice.pagerLabel")}>
                <button
                  type="button"
                  className="icon-btn"
                  disabled={currentPage === 0}
                  title={t("voice.pagePrev")}
                  aria-label={t("voice.pagePrev")}
                  onClick={() => setPage(currentPage - 1)}
                >
                  <ChevronLeft size={16} aria-hidden />
                </button>
                <select
                  className="input"
                  value={currentPage}
                  aria-label={t("voice.pagerLabel")}
                  onChange={(e) => setPage(Number(e.target.value))}
                >
                  {Array.from({ length: pageCount }, (_, p) => (
                    <option key={p} value={p}>
                      {t("voice.pageRange", {
                        from: (p * SEGMENTS_PER_PAGE + 1).toLocaleString(locale),
                        to: Math.min((p + 1) * SEGMENTS_PER_PAGE, script.segments.length).toLocaleString(locale),
                        total: script.segments.length.toLocaleString(locale),
                      })}
                    </option>
                  ))}
                </select>
                <button
                  type="button"
                  className="icon-btn"
                  disabled={currentPage >= pageCount - 1}
                  title={t("voice.pageNext")}
                  aria-label={t("voice.pageNext")}
                  onClick={() => setPage(currentPage + 1)}
                >
                  <ChevronRight size={16} aria-hidden />
                </button>
              </nav>
            ) : null}
          </section>

          <aside className="voice-side">
            <section className="voice-card">
              <h2>{t("voice.voicesTitle")}</h2>
              <p className="field-hint">
                {!hasKey
                  ? t("voice.voicesNeedKey", { provider: providerLabel(config.ttsProvider) })
                  : voicesLoading
                    ? t("common.loading")
                    : voices.length === 0
                      ? t("voice.voicesNone")
                      : t("voice.voicesHint")}
              </p>
              <div className="segmented" role="radiogroup" aria-label={t("voice.voicesTitle")}>
                {(["perSpeaker", "single"] as const).map((m) => (
                  <button
                    key={m}
                    type="button"
                    role="radio"
                    aria-checked={script.voiceMode === m}
                    disabled={running}
                    className={`segmented-btn${script.voiceMode === m ? " is-active" : ""}`}
                    onClick={() => updateScript({ voiceMode: m })}
                  >
                    {m === "single" ? t("voice.modeSingle") : t("voice.modePerSpeaker")}
                  </button>
                ))}
              </div>
              {script.voiceMode === "single" ? (
                voiceSelect(script.singleVoiceId, (id) => chooseVoice(null, id), t("voice.chooseVoice"))
              ) : (
                <ul className="voice-speakers">
                  {script.speakers.map((s) => (
                    <li key={s.id}>
                      <input
                        className="input voice-speaker-name"
                        value={s.name}
                        disabled={running}
                        aria-label={t("voice.speakerName", { id: s.id })}
                        onChange={(e) =>
                          updateScript({
                            speakers: script.speakers.map((x) =>
                              x.id === s.id ? { ...x, name: e.target.value } : x,
                            ),
                          })
                        }
                      />
                      {s.description ? <span className="field-hint">{s.description}</span> : null}
                      {voiceSelect(s.voiceId, (id) => chooseVoice(s.id, id), t("voice.voiceFor", { name: s.name }))}
                    </li>
                  ))}
                </ul>
              )}
            </section>

            <section className="voice-card">
              <h2>{t("voice.costTitle")}</h2>
              <p className="voice-cost">{formatUsd(cost, locale)}</p>
              <p className="field-hint">
                {t("voice.costDetail", {
                  chars: chars.toLocaleString(locale),
                  provider: providerLabel(config.ttsProvider),
                })}
              </p>
              <p className="field-hint">{t("voice.privacy", { provider: providerLabel(config.ttsProvider) })}</p>
            </section>

            {running || resultPath ? (
              <section className="voice-card">
                <h2>{t("voice.outputTitle")}</h2>
                {running ? (
                  <>
                    <div
                      className="job-card-track voice-track"
                      role="progressbar"
                      aria-valuemin={0}
                      aria-valuemax={100}
                      aria-valuenow={Math.round(pct)}
                      aria-label={t("voice.outputTitle")}
                    >
                      <div className="job-card-bar" style={{ width: `${pct}%` }} />
                    </div>
                    <p className="field-hint">
                      {Math.round(pct)} %{progress?.message ? ` · ${progress.message}` : ""}
                      {progress?.stage === "speak" && progress.etaS != null ? ` · ${formatEta(progress.etaS)}` : ""}
                    </p>
                  </>
                ) : resultPath ? (
                  <div className="voice-result">
                    <span className="mono" title={resultPath}>
                      {resultPath.split(/[\\/]/).pop()}
                    </span>
                    <button type="button" className="btn-ghost btn-sm" onClick={() => onOpenResult(resultPath)}>
                      {t("queue.open2")}
                    </button>
                    <button
                      type="button"
                      className="icon-btn"
                      title={t("queue.reveal")}
                      aria-label={t("queue.reveal")}
                      onClick={() => onRevealResult(resultPath)}
                    >
                      <FolderOpen size={16} aria-hidden />
                    </button>
                  </div>
                ) : null}
              </section>
            ) : null}
          </aside>
        </div>
      )}
    </div>
  );
}
