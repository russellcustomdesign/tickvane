// AI pane (pure): types of ai_state, presets of services, error codes → text keys.
export interface AiConfig { kind: "anthropic" | "openai"; base_url: string; model: string; max_tokens: number; price_in: number; price_out: number; daily_limit_usd: number; max_rounds: number }
export interface AiUsage { day: number; usd: number; calls: number; tokens_in: number; tokens_out: number }
/** role: user | assistant | tool | error; tool calls carry the tool name, its arguments and a short result */
/** role "ask": a change the AI waits to be allowed (ask = its number; buttons while it equals AiStateJson.ask). */
export interface AiItem { role: "user" | "assistant" | "tool" | "error" | "ask" | "cut"; text: string; tool: string; args: string; ok: boolean; at: number; ask?: number }
export interface AiStateJson { busy: boolean; config: AiConfig; has_key: boolean; usage: AiUsage; ask?: number | null; items: AiItem[] }

/** Quick choices: the address and a model to start from (the model can be changed). */
export const PRESETS: { label: string; kind: AiConfig["kind"]; base_url: string; model: string }[] = [
  { label: "Claude", kind: "anthropic", base_url: "https://api.anthropic.com", model: "claude-sonnet-5-5" },
  { label: "OpenAI", kind: "openai", base_url: "https://api.openai.com/v1", model: "gpt-4.1" },
  { label: "OpenRouter", kind: "openai", base_url: "https://openrouter.ai/api/v1", model: "anthropic/claude-sonnet-5.5" },
  { label: "Ollama", kind: "openai", base_url: "http://localhost:11434", model: "llama3.1" },
  // Strata (github.com/niko1221/strata) on this computer: OpenAI-compatible at its address + /v1; the model comes from «Модели»
  { label: "Strata", kind: "openai", base_url: "http://127.0.0.1:8080/v1", model: "qwen" },
];

/** The autopilot: on / off, every N minutes, its task; last and next run (ms; next = 0 when off). */
export interface Autopilot { on: boolean; every_min: number; task: string; default_task: string; last: number; next: number }
export const AUTO_EVERY = [15, 30, 60, 120, 240, 720, 1440] as const;

/** Strata launch choices (strata launch --family … --model … --context …). */
export const STRATA_FAMILIES = ["qwen", "qwen36", "gyro"] as const;
export const STRATA_MODELS: Record<string, string[]> = {
  qwen: ["q2_0", "iq2_xs", "iq3_xxs", "iq3_s", "UD-IQ4_XS", "UD-Q4_K_XL"],
  qwen36: ["UD-Q4_K_XL", "UD-Q3_K_XL"],
  gyro: ["Gyro-S", "Gyro-M"],
};
export const STRATA_CONTEXTS = ["16k", "32k", "64k", "128k"] as const;
/** The launch log ends with ✓ (started) or ✕ (failed). */
export function strataDone(log: string): "ok" | "fail" | null { const t = log.trimEnd(); return t.endsWith("✓") ? "ok" : t.endsWith("✕") ? "fail" : null; }

const CODES = ["auth", "rate", "bad_request", "server", "network", "parse", "spend_limit", "no_key", "stopped", "rounds", "ai_busy"];
/** "auth" → "ai.err.auth"; anything else → "ai.err.other". */
export function aiErrorKey(code: string): string { return CODES.includes(code.trim()) ? `ai.err.${code.trim()}` : "ai.err.other"; }
