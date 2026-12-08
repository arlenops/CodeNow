import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  GroupView,
  LaunchOutcome,
  LoginInput,
  Profile,
  SessionView,
  SiteConfig,
  SyncReport,
  TopupView,
} from "./types";

/** Thin wrappers over the `codenow_*` Tauri commands (src-tauri/src/codenow/mod.rs). */
export const codenowApi = {
  getSite: () => invoke<SiteConfig>("codenow_get_site"),
  getSession: () => invoke<SessionView | null>("codenow_get_session"),
  login: (input: LoginInput) => invoke<SessionView>("codenow_login", { input }),
  beginBrowserLogin: () => invoke<void>("codenow_begin_browser_login"),
  logout: (removeCodexConfig: boolean) =>
    invoke<void>("codenow_logout", { removeCodexConfig }),
  profile: () => invoke<Profile>("codenow_profile"),
  groups: () => invoke<GroupView[]>("codenow_groups"),
  createTopup: (amount: number, method: string) =>
    invoke<TopupView>("codenow_create_topup", { amount, method }),
  redeem: (code: string) => invoke<void>("codenow_redeem", { code }),
  sync: (groupId: string) => invoke<SyncReport>("codenow_sync", { groupId }),
  launch: () => invoke<LaunchOutcome>("codenow_launch"),
  restoreCodex: () => invoke<string | null>("codenow_restore_codex"),
  updatesConfigured: () => invoke<boolean>("codenow_updates_configured"),
  checkUpdate: () => invoke<string | null>("codenow_check_update"),
  /** Upstream command: downloads (or reuses the downloaded package), installs, restarts. */
  installUpdate: () => invoke<boolean>("install_update_and_restart"),
};

/** Fired after a browser login comes back through `codenow://auth`. */
export function onSessionChanged(
  handler: (ok: boolean) => void,
): Promise<UnlistenFn> {
  return listen<boolean>("codenow://session-changed", (e) =>
    handler(e.payload),
  );
}

export const queryKeys = {
  site: ["codenow", "site"] as const,
  session: ["codenow", "session"] as const,
  profile: ["codenow", "profile"] as const,
  groups: ["codenow", "groups"] as const,
};
