import { invoke } from "@tauri-apps/api/core";

export interface SharedFolder {
  sharedFolderId: string;
  name: string;
  path: string;
}

export interface Settings {
  launchAtLogin: boolean;
  alertsEnabled: boolean;
}

export type HostServiceState =
  | "running"
  | "stopped"
  | "port_busy"
  | "unavailable";

export interface HostInfo {
  nodeId: string;
  displayName: string;
  magicDnsName: string;
  online: boolean;
  lastSeen: number | null;
}

export interface Bootstrap {
  startScreen: "welcome" | "home";
  folders: SharedFolder[];
  settings: Settings;
  tailscaleAvailable: boolean;
  hostService: HostServiceState;
  hosts: HostInfo[];
}

export interface HostServiceStatus {
  state: HostServiceState;
}

export interface TailscaleCheck {
  available: boolean;
  state: "connected" | "missing" | "not_running" | "error";
  message?: string;
}

export interface Readiness {
  state: "ready" | "unavailable" | "policy_required";
  version?: string;
  availability?: "missing" | "not_running" | "error";
  message?: string;
  versionSupported?: boolean;
  missingAttrs?: string[];
}

export interface QuitWarning {
  count: number;
  title: string;
  body: string;
}

export interface QuitResponse {
  warning: QuitWarning | null;
}

export interface CommandError {
  code: string;
  message: string;
}

export function isCommandError(error: unknown): error is CommandError {
  return (
    typeof error === "object" &&
    error !== null &&
    "code" in error &&
    typeof (error as { code?: unknown }).code === "string"
  );
}

export const api = {
  bootstrap: () => invoke<Bootstrap>("bootstrap"),
  discoverHosts: () => invoke<HostInfo[]>("discover_hosts"),
  ensureHostService: () => invoke<HostServiceStatus>("ensure_host_service"),
  checkTailscale: () => invoke<TailscaleCheck>("check_tailscale"),
  checkReadiness: () => invoke<Readiness>("check_readiness"),
  chooseFolder: () => invoke<string | null>("choose_folder"),
  attachFolder: (path: string) => invoke<SharedFolder>("attach_folder", { path }),
  completeOnboarding: () => invoke<void>("complete_onboarding"),
  removeFolder: (id: string) => invoke<void>("remove_folder", { id }),
  setLaunchAtLogin: (enabled: boolean) =>
    invoke<Settings>("set_launch_at_login", { enabled }),
  setAlertsEnabled: (enabled: boolean) =>
    invoke<Settings>("set_alerts_enabled", { enabled }),
  openExternal: (url: string) => invoke<void>("open_external", { url }),
  copyText: (text: string) => invoke<void>("copy_text", { text }),
  requestQuit: () => invoke<QuitResponse>("request_quit"),
  confirmQuit: () => invoke<void>("confirm_quit"),
};
