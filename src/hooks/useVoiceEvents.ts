import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef, useState } from "react";
import { etaSeconds, isUnfinished, trackEta, type EtaTrack } from "../lib/tts";
import type { VoiceCompletePayload, VoiceProgressPayload } from "../types";

export interface VoiceEvents {
  running: boolean;
  setRunning: React.Dispatch<React.SetStateAction<boolean>>;
  progress: VoiceProgressPayload | null;
  setProgress: React.Dispatch<React.SetStateAction<VoiceProgressPayload | null>>;
  /** Last finished run; `seq` grows so the view can tell a new result from a remount. */
  result: (VoiceCompletePayload & { seq: number }) | null;
  /** The last run if it did not finish; stays until dismissed or the next start. */
  unfinished: VoiceCompletePayload | null;
  setUnfinished: React.Dispatch<React.SetStateAction<VoiceCompletePayload | null>>;
}

/**
 * Narration progress for the lifetime of the app. Lives in `App`, not in the
 * view, for the same reason as dictation: switching modes unmounts the view,
 * and a `voice_complete` that arrives then must still clear `running`.
 */
export function useVoiceEvents(): VoiceEvents {
  const [running, setRunning] = useState(false);
  const [progress, setProgress] = useState<VoiceProgressPayload | null>(null);
  const [result, setResult] = useState<(VoiceCompletePayload & { seq: number }) | null>(null);
  const [unfinished, setUnfinished] = useState<VoiceCompletePayload | null>(null);
  const etaRef = useRef<EtaTrack | null>(null);

  useEffect(() => {
    void invoke<boolean>("voicing_state")
      .then(setRunning)
      .catch(() => {});
  }, []);

  useEffect(() => {
    const stops: Array<() => void> = [];
    let disposed = false;
    const track = (stop: () => void) => {
      if (disposed) stop();
      else stops.push(stop);
    };
    (async () => {
      track(
        await listen<VoiceProgressPayload>("voice_progress", (e) => {
          const now = Date.now();
          const track = trackEta(etaRef.current, e.payload, now);
          etaRef.current = track;
          setProgress({ ...e.payload, etaS: etaSeconds(track, e.payload, now) });
        }),
      );
      track(
        await listen<VoiceCompletePayload>("voice_complete", (e) => {
          setRunning(false);
          setProgress(null);
          etaRef.current = null;
          setResult((prev) => ({ ...e.payload, seq: (prev?.seq ?? 0) + 1 }));
          setUnfinished(isUnfinished(e.payload) ? e.payload : null);
        }),
      );
    })();
    return () => {
      disposed = true;
      for (const stop of stops) stop();
    };
  }, []);

  return { running, setRunning, progress, setProgress, result, unfinished, setUnfinished };
}
