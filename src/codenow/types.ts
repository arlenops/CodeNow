// Mirrors the Rust types in crates/codenow-core and src-tauri/src/codenow.

export type PanelKind = "new_api" | "sub2_api";
export type LoginMode = "password" | "browser" | "both";

export interface GroupPolicy {
  id: string;
  display_name: string;
  description?: string | null;
  default_model: string;
  codex_ready: boolean;
}

export interface SiteConfig {
  site_id: string;
  name: string;
  panel: PanelKind;
  site_url: string;
  api_base_url: string;
  brand: {
    app_name?: string | null;
    logo_url?: string | null;
    primary_color?: string | null;
    support_url?: string | null;
  };
  login: {
    mode: LoginMode;
    bridge_url?: string | null;
    register_url?: string | null;
  };
  groups: GroupPolicy[];
  topup: {
    methods: string[];
    amounts: number[];
    redeem_enabled: boolean;
  };
  notice?: string | null;
  version: number;
}

export interface SessionView {
  user_id: number;
  username: string;
}

export type LoginInput =
  | { type: "password"; username: string; password: string }
  | { type: "two_factor"; challenge?: string | null; code: string };

export interface Profile {
  user_id: number;
  username: string;
  display_name?: string | null;
  balance: number;
  used?: number | null;
}

export interface GroupView {
  id: string;
  display_name: string;
  description?: string | null;
  default_model: string;
  ratio?: number | null;
}

export type TopupView =
  | { type: "opened"; order_id?: string | null }
  | { type: "qr_code"; order_id?: string | null; content: string };

export interface SyncReport {
  group_id: string;
  group_name: string;
  model: string;
  key_name: string;
  key_masked: string;
  config_path: string;
  backup_path?: string | null;
}

export type LaunchOutcome =
  | { type: "started" }
  | { type: "restarted" }
  | { type: "not_installed"; download_url: string }
  | { type: "unsupported" };

/** Error payload of every `codenow_*` command. */
export interface CodeNowError {
  code:
    | "network"
    | "relay"
    | "unauthorized"
    | "two_factor_required"
    | "unsupported"
    | "bad_signature"
    | "invalid"
    | "io"
    | "not_configured"
    | string;
  message: string;
  challenge?: string;
}

export function isCodeNowError(e: unknown): e is CodeNowError {
  return (
    typeof e === "object" &&
    e !== null &&
    "code" in e &&
    "message" in e &&
    typeof (e as CodeNowError).message === "string"
  );
}

export function errorMessage(e: unknown): string {
  if (isCodeNowError(e)) return e.message;
  if (e instanceof Error) return e.message;
  return String(e);
}
