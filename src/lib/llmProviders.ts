import type { AppConfig, LlmProvider } from "../types";

export interface LlmProviderPreset {
  id: LlmProvider;
  label: string;
  /** Endpoint root; `/chat/completions` and `/models` hang off it. */
  baseUrl: string;
  defaultModel: string;
  /** Where the provider hands out API keys (or, for a local server, how to set it up). Checked 2026-12-14. */
  keyUrl?: string;
}

/**
 * Providers exposing an OpenAI-compatible `/chat/completions` and `/models`.
 * Each base URL was probed: all answer `/models` with 400/401 for a bad key
 * rather than 404, so the route exists and the model picker can fill itself.
 *
 * Anthropic and Gemini are reachable through their own OpenAI compatibility
 * layers, not their native APIs — hence the unusual path suffixes.
 */
export const LLM_PROVIDER_PRESETS: LlmProviderPreset[] = [
  {
    id: "deepseek",
    label: "DeepSeek",
    baseUrl: "https://api.deepseek.com",
    defaultModel: "deepseek-v4-pro",
    keyUrl: "https://platform.deepseek.com/api_keys",
  },
  {
    id: "openrouter",
    label: "OpenRouter",
    baseUrl: "https://openrouter.ai/api/v1",
    defaultModel: "google/gemini-2.5-flash",
    keyUrl: "https://openrouter.ai/settings/keys",
  },
  {
    id: "openai",
    label: "OpenAI",
    baseUrl: "https://api.openai.com/v1",
    defaultModel: "gpt-4.1-mini",
    keyUrl: "https://platform.openai.com/api-keys",
  },
  {
    id: "anthropic",
    label: "Anthropic",
    baseUrl: "https://api.anthropic.com/v1",
    defaultModel: "claude-sonnet-5",
    keyUrl: "https://platform.claude.com/settings/keys",
  },
  {
    id: "google",
    label: "Google Gemini",
    baseUrl: "https://generativelanguage.googleapis.com/v1beta/openai",
    defaultModel: "gemini-2.5-flash",
    keyUrl: "https://aistudio.google.com/apikey",
  },
  {
    id: "mistral",
    label: "Mistral",
    baseUrl: "https://api.mistral.ai/v1",
    defaultModel: "mistral-medium-latest",
    keyUrl: "https://console.mistral.ai/api-keys",
  },
  {
    id: "groq",
    label: "Groq",
    baseUrl: "https://api.groq.com/openai/v1",
    defaultModel: "llama-3.3-70b-versatile",
    keyUrl: "https://console.groq.com/keys",
  },
  {
    id: "xai",
    label: "xAI Grok",
    baseUrl: "https://api.x.ai/v1",
    defaultModel: "grok-4",
    keyUrl: "https://console.x.ai",
  },
  {
    id: "together",
    label: "Together AI",
    baseUrl: "https://api.together.xyz/v1",
    defaultModel: "meta-llama/Llama-3.3-70B-Instruct-Turbo",
    keyUrl: "https://api.together.ai/settings/api-keys",
  },
  {
    id: "ollama",
    label: "Ollama (local)",
    baseUrl: "http://localhost:11434/v1",
    defaultModel: "llama3.1",
    keyUrl: "https://ollama.com/download",
  },
  {
    id: "lmstudio",
    label: "LM Studio (local)",
    baseUrl: "http://localhost:1234/v1",
    defaultModel: "",
    keyUrl: "https://lmstudio.ai/docs/developer",
  },
  {
    id: "custom",
    label: "Custom",
    baseUrl: "",
    defaultModel: "",
  },
];

/**
 * Mirrors `is_local_endpoint` in `src-tauri/src/config.rs`; a Rust test asserts
 * the two agree. A model server on this machine authenticates nothing, so the
 * summary must not be treated as disabled just because the key field is empty.
 */
export function isLocalEndpoint(apiBaseUrl: string): boolean {
  const url = apiBaseUrl.trim().toLowerCase();
  const rest = url.replace(/^https?:\/\//, "");
  const authority = rest.split(/[/?#]/)[0] ?? "";
  const host = authority.replace(/:\d+$/, "").replace(/^\[|\]$/g, "");
  return (
    host === "localhost" ||
    host === "127.0.0.1" ||
    host === "0.0.0.0" ||
    host === "::1" ||
    host.endsWith(".localhost")
  );
}

/** True when the LLM can be reached at all — a key, or a server on this machine. */
export function canCallLlm(config: { apiKey: string; apiBaseUrl: string }): boolean {
  return config.apiKey.trim() !== "" || isLocalEndpoint(config.apiBaseUrl);
}

/** True when a summary would actually run with this configuration. */
export function summaryWouldRun(config: {
  includeSummary: boolean;
  apiKey: string;
  apiBaseUrl: string;
}): boolean {
  return config.includeSummary && canCallLlm(config);
}

export function presetFor(id: LlmProvider): LlmProviderPreset {
  return LLM_PROVIDER_PRESETS.find((p) => p.id === id) ?? LLM_PROVIDER_PRESETS[0];
}

/** Switching to a named provider fills URL and model; `custom` keeps the current values. */
export function applyProvider(config: AppConfig, id: LlmProvider): AppConfig {
  if (id === "custom") {
    return { ...config, llmProvider: id };
  }
  const preset = presetFor(id);
  return {
    ...config,
    llmProvider: id,
    apiBaseUrl: preset.baseUrl,
    apiModel: preset.defaultModel || config.apiModel,
  };
}

/**
 * Best guess for a store written before `llmProvider` existed, or edited by
 * hand. Matched on host so a trailing path or `/v1` suffix does not matter.
 */
export function providerForUrl(apiBaseUrl: string): LlmProvider {
  const url = apiBaseUrl.trim().toLowerCase();
  if (url.length === 0) return "deepseek";
  const match = LLM_PROVIDER_PRESETS.find((p) => {
    if (!p.baseUrl) return false;
    const host = p.baseUrl.replace(/^https?:\/\//, "").split("/")[0];
    return url.includes(host);
  });
  return match?.id ?? "custom";
}
