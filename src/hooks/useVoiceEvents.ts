import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import type { VoiceCompletePayload, VoiceProgressPayload } from "../types";

export interface VoiceEvents {
  running: boolean;
  setRunning: React.Dispatch<React.SetStateAction<boolean>>;
  progress: VoiceProgressPayload | null;
  setProgress: React.Dispatch<React.SetStateAction<VoiceProgressPayload | null>>;
  /** Last finished run; `seq` grows so the view can tell a new result from a remount. */
  result: (VoiceCompletePayload & { seq: number }) | null;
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
          setProgress(e.payload);
        }),
      );
      track(
        await listen<VoiceCompletePayload>("voice_complete", (e) => {
          setRunning(false);
          setProgress(null);
          setResult((prev) => ({ ...e.payload, seq: (prev?.seq ?? 0) + 1 }));
        }),
      );
    })();
    return () => {
      disposed = true;
      for (const stop of stops) stop();
    };
  }, []);

  return { running, setRunning, progress, setProgress, result };
}
