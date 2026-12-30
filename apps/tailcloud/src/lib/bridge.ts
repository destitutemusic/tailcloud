import { invoke } from "@tauri-apps/api/core";

export interface SharedFolder {
  sharedFolderId: string;
  name: string;
  path: string;
  available: boolean;
}

export interface FileEntry {
  name: string;
  isDir: boolean;
  size: number | null;
  modified: string | null;
}

export type LinkStatus = "active" | "expired" | "revoked";
export type LinkTargetKind = "file" | "folder";

export interface ShareLink {
  id: string;
  kind: "download" | "drop" | string;
  sharedFolderId: string;
  target: string;
  targetKind: LinkTargetKind;
  label: string | null;
  expiryDays: number | null;
  createdAt: number;
  expiresAt: number | null;
  revoked: boolean;
  passwordSet: boolean;
  status: LinkStatus;
  url: string;
  requestedBy: string | null;
  lastActivityAt: number | null;
}

export interface LinkEvent {
  id: number;
  linkId: string;
  timestamp: number;
  event: string;
  name: string | null;
  sizeBytes: number | null;
  completed: boolean | null;
  recipientIp: string | null;
  loginName: string | null;
}

export interface LinkRequestPolicy {
  sharedFolderId: string;
  requestsEnabled: boolean;
  allowedKinds: string[];
  maxExpiryDays: number | null;
  passwordRequired: boolean;
}

export type LinkPasswordAction = "keep" | "set" | "remove";

export interface LinkRequestShareLink {
  token: string;
  path: string;
  kind: string;
  sharedFolderId: string;
  target: string;
  expiryDays: number | null;
  status: LinkStatus;
  expiresAt: string | null;
  url: string;
}

export interface LinkRequestItem {
  id: string;
  sharedFolderId: string;
  target: string;
  kind: "download" | "drop" | string;
  expiryDays: number | null;
  passwordSet: boolean;
  status: LinkStatus;
  createdAt: string;
  expiresAt: string | null;
  requestedBy: string;
  shareLink: LinkRequestShareLink;
}

export interface LinkRequestResult {
  granted: boolean;
  request: LinkRequestItem | null;
  reason: string | null;
  message: string | null;
}

export type FunnelState = "ready" | "approval_required" | "ports_taken";

export interface FunnelStatus {
  state: FunnelState;
  funnelPort: number | null;
  linkPort: number;
  command: string | null;
  mounted: boolean;
}

export interface Settings {
  launchAtLogin: boolean;
  alertsEnabled: boolean;
  autoUpdateEnabled: boolean;
}

export type UpdateState =
  | "idle"
  | "checking"
  | "downloading"
  | "ready_to_restart"
  | "up_to_date"
  | "error";

export interface UpdateStatus {
  state: UpdateState;
  currentVersion: string;
  version?: string | null;
  notes?: string | null;
  date?: string | null;
  message?: string | null;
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
  pendingNodeId?: string | null;
}

export interface Bootstrap {
  platform?: "desktop" | "mobile";
  startScreen: "welcome" | "home" | "devices";
  folders: SharedFolder[];
  settings: Settings;
  tailscaleAvailable: boolean;
  tailscaleState: "connected" | "missing" | "not_running" | "error";
  hostService: HostServiceState;
  hosts: HostInfo[];
  mobileListenerError?: string | null;
}

export interface HostServiceBinding {
  addr: string;
  error: string;
}

export interface HostServiceStatus {
  state: HostServiceState;
  boundAddrs?: string[];
  skippedAddrs?: HostServiceBinding[];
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
  confirmHostNodeChange: (host: string) =>
    invoke<HostInfo[]>("confirm_host_node_change", { host }),
  rejectHostNodeChange: (host: string) =>
    invoke<HostInfo[]>("reject_host_node_change", { host }),
  mobileTakeSharedFiles: () =>
    invoke<string[]>("mobile_take_shared_files"),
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
  setAutoUpdateEnabled: (enabled: boolean) =>
    invoke<Settings>("set_auto_update_enabled", { enabled }),
  getUpdateStatus: () => invoke<UpdateStatus>("get_update_status"),
  checkForUpdates: () => invoke<UpdateStatus>("check_for_updates"),
  installUpdate: () => invoke<void>("install_update"),
  openExternal: (url: string) => invoke<void>("open_external", { url }),
  copyText: (text: string) => invoke<void>("copy_text", { text }),
  requestQuit: () => invoke<QuitResponse>("request_quit"),
  confirmQuit: () => invoke<void>("confirm_quit"),
  clientListShares: (host: string) =>
    invoke<string[]>("client_list_shares", { host }),
  clientListFolder: (host: string, share: string, path: string[]) =>
    invoke<FileEntry[]>("client_list_folder", { host, share, path }),
  clientGetLinkRequestPolicy: (host: string, sharedFolderId: string) =>
    invoke<LinkRequestPolicy>("client_get_link_request_policy", {
      host,
      sharedFolderId,
    }),
  clientSubmitLinkRequest: (
    host: string,
    sharedFolderId: string,
    target: string,
    kind: string,
    expiryDays: number | null,
    password: string | null,
  ) =>
    invoke<LinkRequestResult>("client_submit_link_request", {
      host,
      sharedFolderId,
      target,
      kind,
      expiryDays,
      password,
    }),
  clientListLinkRequests: (host: string) =>
    invoke<LinkRequestItem[]>("client_list_link_requests", { host }),
  clientDownloadFile: (
    host: string,
    share: string,
    path: string[],
    name: string,
  ) => invoke<void>("client_download_file", { host, share, path, name }),
  pickUploadFiles: () => invoke<string[]>("pick_upload_files"),
  clientUploadFile: (
    host: string,
    share: string,
    path: string[],
    localPath: string,
  ) =>
    invoke<void>("client_upload_file", { host, share, path, localPath }),
  clientCreateFolder: (
    host: string,
    share: string,
    path: string[],
    name: string,
  ) => invoke<void>("client_create_folder", { host, share, path, name }),
  clientRenameItem: (
    host: string,
    share: string,
    path: string[],
    oldName: string,
    newName: string,
  ) =>
    invoke<void>("client_rename_item", {
      host,
      share,
      path,
      oldName,
      newName,
    }),
  clientDeleteItem: (
    host: string,
    share: string,
    path: string[],
    name: string,
  ) => invoke<void>("client_delete_item", { host, share, path, name }),
  listHostFolder: (id: string) =>
    invoke<FileEntry[]>("list_host_folder", { id }),
  createShareLink: (
    sharedFolderId: string,
    target: string,
    label: string | null,
    expiryDays: number | null,
    password: string | null,
  ) =>
    invoke<ShareLink>("create_share_link", {
      sharedFolderId,
      target,
      label,
      expiryDays,
      password,
    }),
  createDropLink: (
    sharedFolderId: string,
    target: string,
    label: string | null,
    expiryDays: number | null,
    password: string | null,
  ) =>
    invoke<ShareLink>("create_drop_link", {
      sharedFolderId,
      target,
      label,
      expiryDays,
      password,
    }),
  listShareLinks: (sharedFolderId: string) =>
    invoke<ShareLink[]>("list_share_links", { sharedFolderId }),
  editShareLink: (
    id: string,
    label: string | null,
    expiryDays: number | null,
    updateExpiry: boolean,
    passwordAction: LinkPasswordAction,
    password: string | null,
  ) =>
    invoke<ShareLink>("edit_share_link", {
      id,
      label,
      expiryDays,
      updateExpiry,
      passwordAction,
      password,
    }),
  revokeShareLink: (id: string) =>
    invoke<ShareLink>("revoke_share_link", { id }),
  deleteShareLink: (id: string) =>
    invoke<void>("delete_share_link", { id }),
  setShareLinkPassword: (id: string, password: string | null) =>
    invoke<ShareLink>("set_share_link_password", { id, password }),
  listLinkEvents: (id: string) =>
    invoke<LinkEvent[]>("list_link_events", { id }),
  clearLinkEvents: (id: string) =>
    invoke<void>("clear_link_events", { id }),
  getLinkRequestPolicy: (sharedFolderId: string) =>
    invoke<LinkRequestPolicy>("get_link_request_policy", { sharedFolderId }),
  setLinkRequestPolicy: (
    sharedFolderId: string,
    requestsEnabled: boolean,
    allowedKinds: string[],
    maxExpiryDays: number | null,
    passwordRequired: boolean,
  ) =>
    invoke<LinkRequestPolicy>("set_link_request_policy", {
      sharedFolderId,
      requestsEnabled,
      allowedKinds,
      maxExpiryDays,
      passwordRequired,
    }),
  getFunnelStatus: () => invoke<FunnelStatus>("get_funnel_status"),
};
