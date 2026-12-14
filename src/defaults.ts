import type { AppConfig } from "./types";

/** Default settings; API key is entered by the user and stored locally only. */
export const defaultConfig = (): AppConfig => ({
  apiKey: "",
  apiBaseUrl: "https://api.deepseek.com",
  apiModel: "deepseek-v4-pro",
  llmProvider: "deepseek",
  whisperModel: "turbo",
  language: "auto",
  summaryLanguage: "system",
  useGpu: true,
  deleteSourceAfterSuccess: false,
  includeMeta: true,
  includeSummary: true,
  includeTranscript: true,
  preventSleep: true,
  diarizationEnabled: false,
  maxSpeakers: 0,
  dictationModel: "small",
  microphoneName: "",
  uiLanguage: "system",
  podcastOutputDir: "",
  podcastRecents: [],
  ttsProvider: "elevenlabs",
  elevenlabsApiKey: "",
  elevenlabsModel: "eleven_v4",
  xaiApiKey: "",
});
