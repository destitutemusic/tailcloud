import { useEffect, useRef, useState, type ReactNode } from "react";
import { AttachScreen } from "./components/AttachScreen";
import { ClientFilesScreen, type UploadProgress } from "./components/ClientFilesScreen";
import { ClientFoldersScreen } from "./components/ClientFoldersScreen";
import { DeleteEntryDialog } from "./components/DeleteEntryDialog";
import { DeleteLinkDialog } from "./components/DeleteLinkDialog";
import { DevicesScreen } from "./components/DevicesScreen";
import { EditLinkDialog } from "./components/EditLinkDialog";
import { HomeScreen } from "./components/HomeScreen";
import { RequestLinkDialog } from "./components/RequestLinkDialog";
import { HostFolderScreen } from "./components/HostFolderScreen";
import { LinkLogDialog } from "./components/LinkLogDialog";
import { MobileHostsScreen } from "./components/MobileHostsScreen";
import { NewFolderDialog } from "./components/NewFolderDialog";
import { PolicyStepScreen, type PolicyRequirement } from "./components/PolicyStepScreen";
import { PortBusyScreen } from "./components/PortBusyScreen";
import { QuitWarningDialog } from "./components/QuitWarningDialog";
import { RemoveFolderDialog } from "./components/RemoveFolderDialog";
import { RenameDialog } from "./components/RenameDialog";
import { RevokeLinkDialog } from "./components/RevokeLinkDialog";
import { SettingsScreen } from "./components/SettingsScreen";
import { ShareFlow } from "./components/ShareFlow";
import { Shell, type HostSection } from "./components/Shell";
import { TailscaleRequiredScreen } from "./components/TailscaleRequiredScreen";
import { UpdateRestartDialog } from "./components/UpdateRestartDialog";
import { WelcomeScreen } from "./components/WelcomeScreen";
import {
  api,
  isCommandError,
  type CommandError,
  type FileEntry,
  type HostInfo,
  type LinkRequestItem,
  type QuitWarning,
  type Readiness,
  type Settings,
  type ShareLink,
  type SharedFolder,
  type TailscaleCheck,
  type UpdateStatus,
} from "./lib/bridge";
import {
  ADMIN_POLICY_URL,
  ATTACH_ERROR_COPY,
  POLICY_SNIPPET,
  REMOVE_ERROR_COPY,
  TAILSCALE_DOWNLOAD_URL,
} from "./lib/constants";
import { systemUiClock, useNowSeconds, type UiClock } from "./lib/clock";
import { humanShareLabel } from "./lib/files";

type Screen =
  | "loading"
  | "welcome"
  | "tailscale-required"
  | "attach"
  | "policy"
  | "port-busy"
  | "home"
  | "devices"
  | "settings"
  | "host-folder"
  | "client-folders"
  | "client-files";

type PolicyOrigin = "onboarding" | "home";

function folderNameFromPath(path: string): string {
  const parts = path.split(/[\\/]/).filter(Boolean);
  return parts.at(-1) ?? path;
}

function policyFromReadiness(readiness: Readiness): PolicyRequirement {
  return {
    version: readiness.version ?? "",
    versionSupported: readiness.versionSupported ?? true,
    missingAttrs: readiness.missingAttrs ?? [],
  };
}

function hostKey(host: HostInfo): string {
  return host.nodeId || host.magicDnsName || host.displayName;
}

function isSameHost(a: HostInfo, b: HostInfo): boolean {
  if (a.nodeId && b.nodeId && a.nodeId === b.nodeId) return true;
  return a.magicDnsName === b.magicDnsName;
}

const KNOWN_COMMAND_CODES = new Set([
  "access_denied",
  "not_found",
  "unreachable",
  "invalid_response",
  "invalid_name",
  "conflict",
  "io_error",
  "tailscale_unavailable",
  "invalid_host",
  "open_failed",
]);

function toCommandError(error: unknown, fallbackCode: string): CommandError {
  if (isCommandError(error)) return error;
  if (typeof error === "string") {
    if (KNOWN_COMMAND_CODES.has(error)) return { code: error, message: error };
    return { code: fallbackCode, message: error };
  }
  if (error instanceof Error) {
    return { code: fallbackCode, message: error.message };
  }
  return { code: fallbackCode, message: "" };
}

function hostConflictOr(error: unknown, fallback: string): string {
  if (isCommandError(error) && error.code === "conflict") {
    return "An item with that name already exists here.";
  }
  return fallback;
}

interface AppProps {
  clock?: UiClock;
  refreshIntervalMs?: number;
}

export default function App({
  clock = systemUiClock,
  refreshIntervalMs = 30_000,
}: AppProps = {}) {
  const nowSeconds = useNowSeconds(clock, refreshIntervalMs);
  const [platform, setPlatform] = useState<"desktop" | "mobile">("desktop");
  const [mobileListenerError, setMobileListenerError] = useState<string | null>(
    null,
  );
  const [sharedFiles, setSharedFiles] = useState<string[]>([]);
  const [screen, setScreen] = useState<Screen>("loading");
  const [folders, setFolders] = useState<SharedFolder[]>([]);
  const [settings, setSettings] = useState<Settings>({
    launchAtLogin: true,
    alertsEnabled: true,
    autoUpdateEnabled: true,
  });
  const [hosts, setHosts] = useState<HostInfo[]>([]);
  const [hostsLoading, setHostsLoading] = useState(false);
  const [portBusyChecking, setPortBusyChecking] = useState(false);
  const [portBusyFailed, setPortBusyFailed] = useState(false);

  const [tailscaleAvailable, setTailscaleAvailable] = useState(false);
  const [tailscaleState, setTailscaleState] =
    useState<TailscaleCheck["state"]>("missing");
  const [checkingTailscale, setCheckingTailscale] = useState(false);
  const [tailscaleRecheckFailed, setTailscaleRecheckFailed] = useState(false);

  const [policy, setPolicy] = useState<PolicyRequirement | null>(null);
  const [policyOrigin, setPolicyOrigin] = useState<PolicyOrigin>("onboarding");
  const [policyChecking, setPolicyChecking] = useState(false);
  const [policyRecheckFailed, setPolicyRecheckFailed] = useState(false);

  const [readinessBusy, setReadinessBusy] = useState(false);
  const [attachingFolderName, setAttachingFolderName] = useState<string | null>(
    null,
  );
  const [attachError, setAttachError] = useState<string | null>(null);

  const [removeTarget, setRemoveTarget] = useState<SharedFolder | null>(null);
  const [removePending, setRemovePending] = useState(false);
  const [removeError, setRemoveError] = useState<string | null>(null);

  const [settingsPending, setSettingsPending] = useState<string | null>(null);
  const [settingsError, setSettingsError] = useState<string | null>(null);
  const [quitWarning, setQuitWarning] = useState<QuitWarning | null>(null);
  const [updateStatus, setUpdateStatus] = useState<UpdateStatus>({
    state: "idle",
    currentVersion: "",
  });
  const [updateActionPending, setUpdateActionPending] = useState(false);
  const [updateDismissedVersion, setUpdateDismissedVersion] = useState<
    string | null
  >(null);
  const [updateError, setUpdateError] = useState<string | null>(null);

  // Host local Shared Folder view.
  const [hostFolder, setHostFolder] = useState<SharedFolder | null>(null);
  const [hostFolderTab, setHostFolderTab] = useState<"contents" | "links">(
    "contents",
  );
  const [hostFolderEntries, setHostFolderEntries] = useState<FileEntry[]>([]);
  const [hostFolderLoading, setHostFolderLoading] = useState(false);
  const [hostFolderError, setHostFolderError] = useState<string | null>(null);
  const hostFolderRequestRef = useRef(0);

  // Share Links for the open Host Shared Folder.
  const [hostFolderLinks, setHostFolderLinks] = useState<ShareLink[]>([]);
  const [hostFolderLinksLoading, setHostFolderLinksLoading] = useState(false);
  const [hostFolderLinksError, setHostFolderLinksError] = useState<string | null>(
    null,
  );
  const hostFolderLinksRequestRef = useRef(0);
  const [shareTarget, setShareTarget] = useState<FileEntry | null>(null);
  const [editTarget, setEditTarget] = useState<ShareLink | null>(null);
  const [logTarget, setLogTarget] = useState<ShareLink | null>(null);
  const [revokeTarget, setRevokeTarget] = useState<ShareLink | null>(null);
  const [revokePending, setRevokePending] = useState(false);
  const [revokeError, setRevokeError] = useState<string | null>(null);
  const [deleteLinkTarget, setDeleteLinkTarget] = useState<ShareLink | null>(null);
  const [deleteLinkPending, setDeleteLinkPending] = useState(false);
  const [deleteLinkError, setDeleteLinkError] = useState<string | null>(null);

  // Client browsing over Taildrive.
  const [selectedHost, setSelectedHost] = useState<HostInfo | null>(null);
  const [clientShares, setClientShares] = useState<string[]>([]);
  const [missingShares, setMissingShares] = useState<string[]>([]);
  const [clientSharesLoading, setClientSharesLoading] = useState(false);
  const [clientSharesError, setClientSharesError] = useState<CommandError | null>(
    null,
  );
  const knownSharesRef = useRef<Record<string, string[]>>({});
  const sharesRequestRef = useRef(0);

  const [activeShare, setActiveShare] = useState<string | null>(null);
  const [clientPath, setClientPath] = useState<string[]>([]);
  const [clientEntries, setClientEntries] = useState<FileEntry[]>([]);
  const [clientEntriesLoading, setClientEntriesLoading] = useState(false);
  const [clientError, setClientError] = useState<CommandError | null>(null);
  const [clientUpload, setClientUpload] = useState<UploadProgress | null>(null);
  const [clientDownloadingName, setClientDownloadingName] = useState<
    string | null
  >(null);
  const [clientActionError, setClientActionError] = useState<string | null>(
    null,
  );
  const [clientUploadErrors, setClientUploadErrors] = useState<string[]>([]);
  const [clientRequests, setClientRequests] = useState<LinkRequestItem[]>([]);
  const [clientRequestsLoading, setClientRequestsLoading] = useState(false);
  const [clientRequestsError, setClientRequestsError] = useState<string | null>(
    null,
  );
  const [requestTarget, setRequestTarget] = useState<FileEntry | null>(null);
  const clientRequestsRequestRef = useRef(0);
  const folderRequestRef = useRef(0);

  const [newFolderOpen, setNewFolderOpen] = useState(false);
  const [newFolderPending, setNewFolderPending] = useState(false);
  const [newFolderError, setNewFolderError] = useState<string | null>(null);

  const [renameTarget, setRenameTarget] = useState<FileEntry | null>(null);
  const [renamePending, setRenamePending] = useState(false);
  const [renameError, setRenameError] = useState<string | null>(null);

  const [deleteTarget, setDeleteTarget] = useState<FileEntry | null>(null);
  const [deletePending, setDeletePending] = useState(false);
  const [deleteError, setDeleteError] = useState<string | null>(null);

  const activeHost = selectedHost
    ? hosts.find((item) => isSameHost(item, selectedHost)) ?? selectedHost
    : null;

  const refreshHosts = async (
    showLoading: boolean,
  ): Promise<HostInfo[] | null> => {
    if (showLoading) setHostsLoading(true);
    try {
      const next = await api.discoverHosts();
      setHosts(next);
      return next;
    } catch {
      // Keep the previous list if discovery could not run right now.
      return null;
    } finally {
      if (showLoading) setHostsLoading(false);
    }
  };

  useEffect(() => {
    let active = true;
    api
      .bootstrap()
      .then((data) => {
        if (!active) return;
        setPlatform(data.platform === "mobile" ? "mobile" : "desktop");
        setMobileListenerError(data.mobileListenerError ?? null);
        setFolders(data.folders);
        setSettings(data.settings);
        setTailscaleAvailable(data.tailscaleAvailable);
        setTailscaleState(data.tailscaleState);
        setHosts(data.hosts);
        setPortBusyFailed(false);
        if (data.hostService === "port_busy") {
          setScreen("port-busy");
        } else {
          setScreen(data.startScreen);
        }
        void api
          .discoverHosts()
          .then((next) => {
            if (active) setHosts(next);
          })
          .catch(() => {});
      })
      .catch(() => {
        if (active) setScreen("welcome");
      });
    return () => {
      active = false;
    };
  }, []);

  const loaded = screen !== "loading";
  useEffect(() => {
    if (!loaded) return;
    const timer = window.setInterval(
      () => {
        void api
          .discoverHosts()
          .then((next) => setHosts(next))
          .catch(() => {});
      },
      platform === "mobile" ? 5_000 : 30_000,
    );
    return () => window.clearInterval(timer);
  }, [loaded, platform]);

  useEffect(() => {
    if (platform !== "mobile") return;
    let active = true;
    const poll = () => {
      void api
        .mobileTakeSharedFiles()
        .then((files) => {
          if (!active || files.length === 0) return;
          setSharedFiles((previous) =>
            Array.from(new Set([...previous, ...files])),
          );
        })
        .catch(() => {});
    };
    poll();
    const timer = window.setInterval(poll, 3_000);
    return () => {
      active = false;
      window.clearInterval(timer);
    };
  }, [platform]);

  useEffect(() => {
    if (!loaded || platform !== "desktop") return;
    let active = true;
    const poll = () => {
      void api
        .getUpdateStatus()
        .then((status) => {
          if (active) setUpdateStatus(status);
        })
        .catch(() => {});
    };
    poll();
    const timer = window.setInterval(poll, 3_000);
    return () => {
      active = false;
      window.clearInterval(timer);
    };
  }, [loaded, platform]);

  const handleConfirmNodeChange = async (host: HostInfo) => {
    const next = await api.confirmHostNodeChange(host.magicDnsName);
    setHosts(next);
  };

  const handleRejectNodeChange = async (host: HostInfo) => {
    const next = await api.rejectHostNodeChange(host.magicDnsName);
    setHosts(next);
  };

  const checkTailscale = async (): Promise<TailscaleCheck | null> => {
    try {
      return await api.checkTailscale();
    } catch {
      return null;
    }
  };

  const handleGetStarted = async () => {
    setCheckingTailscale(true);
    const result = await checkTailscale();
    setCheckingTailscale(false);
    if (result?.available) {
      setTailscaleAvailable(true);
      setTailscaleState(result.state);
      setScreen("attach");
    } else {
      setTailscaleAvailable(false);
      setTailscaleState(result?.state ?? "error");
      setTailscaleRecheckFailed(false);
      setScreen("tailscale-required");
    }
  };

  const handleRecheckTailscale = async () => {
    setCheckingTailscale(true);
    setTailscaleRecheckFailed(false);
    const result = await checkTailscale();
    setCheckingTailscale(false);
    if (result?.available) {
      setTailscaleAvailable(true);
      setTailscaleState(result.state);
      setTailscaleRecheckFailed(false);
      setScreen("attach");
    } else {
      setTailscaleState(result?.state ?? "error");
      setTailscaleRecheckFailed(true);
    }
  };

  const handleHomeRecheckTailscale = async () => {
    setCheckingTailscale(true);
    const result = await checkTailscale();
    setCheckingTailscale(false);
    if (result?.available) {
      setTailscaleAvailable(true);
      setTailscaleState(result.state);
      const service = await api.ensureHostService().catch(() => null);
      if (service?.state === "port_busy") {
        setPortBusyFailed(false);
        setScreen("port-busy");
        return;
      }
      void refreshHosts(false);
    } else {
      setTailscaleAvailable(false);
      setTailscaleState(result?.state ?? "error");
      setTailscaleRecheckFailed(false);
      setScreen("tailscale-required");
    }
  };

  const handlePortBusyRecheck = async () => {
    if (portBusyChecking) return;
    setPortBusyChecking(true);
    setPortBusyFailed(false);
    try {
      const status = await api.ensureHostService();
      if (status.state === "running") {
        setPortBusyChecking(false);
        setScreen("home");
        void refreshHosts(true);
        return;
      }
      if (status.state === "unavailable") {
        setTailscaleAvailable(false);
        setTailscaleState("missing");
        setTailscaleRecheckFailed(false);
        setPortBusyChecking(false);
        setScreen("tailscale-required");
        return;
      }
      if (status.state === "port_busy") {
        setPortBusyFailed(true);
      } else {
        setPortBusyChecking(false);
        setScreen("home");
        return;
      }
    } catch {
      setPortBusyFailed(true);
    } finally {
      setPortBusyChecking(false);
    }
  };

  const showPolicy = (readiness: Readiness, origin: PolicyOrigin) => {
    setPolicy(policyFromReadiness(readiness));
    setPolicyOrigin(origin);
    setPolicyRecheckFailed(false);
    setScreen("policy");
  };

  const handleChooseFolder = async () => {
    if (readinessBusy || attachingFolderName) return;
    setReadinessBusy(true);
    setAttachError(null);
    let readiness: Readiness;
    try {
      readiness = await api.checkReadiness();
    } catch {
      setReadinessBusy(false);
      setAttachError(ATTACH_ERROR_COPY);
      return;
    }
    setReadinessBusy(false);

    if (readiness.state === "unavailable") {
      setTailscaleAvailable(false);
      setTailscaleState(readiness.availability ?? "error");
      setTailscaleRecheckFailed(false);
      setScreen("tailscale-required");
      return;
    }
    if (readiness.state === "policy_required") {
      showPolicy(
        readiness,
        screen === "home" || screen === "settings" || screen === "devices"
          ? "home"
          : "onboarding",
      );
      return;
    }

    let path: string | null;
    try {
      path = await api.chooseFolder();
    } catch {
      setAttachError(ATTACH_ERROR_COPY);
      return;
    }
    if (!path) return;

    setAttachingFolderName(folderNameFromPath(path));
    try {
      const folder = await api.attachFolder(path);
      setFolders((previous) => [...previous, folder]);
      setAttachError(null);
      const service = await api.ensureHostService().catch(() => null);
      if (service?.state === "port_busy") {
        setPortBusyFailed(false);
        setScreen("port-busy");
        return;
      }
      setScreen("home");
    } catch (error) {
      if (isCommandError(error) && error.code === "not_ready") {
        try {
          const next = await api.checkReadiness();
          if (next.state === "policy_required") {
            showPolicy(
              next,
              screen === "home" || screen === "settings" || screen === "devices"
                ? "home"
                : "onboarding",
            );
            return;
          }
          if (next.state === "unavailable") {
            setTailscaleAvailable(false);
            setTailscaleState(next.availability ?? "error");
            setTailscaleRecheckFailed(false);
            setScreen("tailscale-required");
            return;
          }
        } catch {
          // Fall through to the generic attach error.
        }
      }
      setAttachError(ATTACH_ERROR_COPY);
    } finally {
      setAttachingFolderName(null);
    }
  };

  const handleNotNow = async () => {
    try {
      await api.completeOnboarding();
    } catch {
      // The local store save is best-effort; Home still opens.
    }
    setAttachError(null);
    setScreen("home");
  };

  const handlePolicyRecheck = async () => {
    setPolicyChecking(true);
    setPolicyRecheckFailed(false);
    const readiness: Readiness | null = await api
      .checkReadiness()
      .catch(() => null);
    setPolicyChecking(false);
    if (readiness?.state === "ready") {
      setScreen(policyOrigin === "home" ? "home" : "attach");
      return;
    }
    if (readiness?.state === "policy_required") {
      setPolicy(policyFromReadiness(readiness));
      setPolicyRecheckFailed(true);
      return;
    }
    if (readiness?.state === "unavailable") {
      setTailscaleAvailable(false);
      setTailscaleState(readiness.availability ?? "error");
      setTailscaleRecheckFailed(false);
      setScreen("tailscale-required");
      return;
    }
    setPolicyRecheckFailed(true);
  };

  const handleCopySnippet = () => {
    void api.copyText(POLICY_SNIPPET).catch(() => {});
  };

  const handleOpenAdmin = () => {
    void api.openExternal(ADMIN_POLICY_URL).catch(() => {});
  };

  const handleOpenDownload = () => {
    void api.openExternal(TAILSCALE_DOWNLOAD_URL).catch(() => {});
  };

  const handleRemoveRequest = (folder: SharedFolder) => {
    setRemoveTarget(folder);
    setRemoveError(null);
  };

  const handleRemoveConfirm = async () => {
    if (!removeTarget || removePending) return;
    setRemovePending(true);
    setRemoveError(null);
    try {
      await api.removeFolder(removeTarget.sharedFolderId);
      const remaining = folders.filter(
        (folder) => folder.sharedFolderId !== removeTarget.sharedFolderId,
      );
      setFolders(remaining);
      if (
        screen === "host-folder" &&
        hostFolder?.sharedFolderId === removeTarget.sharedFolderId
      ) {
        setHostFolder(null);
        setHostFolderLinks([]);
        setShareTarget(null);
        setRevokeTarget(null);
        setScreen("home");
      }
      setRemoveTarget(null);
    } catch {
      setRemoveError(REMOVE_ERROR_COPY);
    } finally {
      setRemovePending(false);
    }
  };

  const handleToggleLaunchAtLogin = async (enabled: boolean) => {
    setSettingsPending("launch");
    setSettingsError(null);
    try {
      setSettings(await api.setLaunchAtLogin(enabled));
    } catch {
      setSettingsError("Couldn't update launch at login. Try again.");
    } finally {
      setSettingsPending(null);
    }
  };

  const handleToggleAlerts = async (enabled: boolean) => {
    setSettingsPending("alerts");
    setSettingsError(null);
    try {
      setSettings(await api.setAlertsEnabled(enabled));
    } catch {
      setSettingsError("Couldn't update desktop alerts. Try again.");
    } finally {
      setSettingsPending(null);
    }
  };

  const handleToggleAutoUpdate = async (enabled: boolean) => {
    setSettingsPending("updates");
    setSettingsError(null);
    try {
      setSettings(await api.setAutoUpdateEnabled(enabled));
      if (!enabled) {
        setUpdateDismissedVersion(null);
        setUpdateError(null);
        setUpdateStatus((previous) => ({
          state: "idle",
          currentVersion: previous.currentVersion,
        }));
      }
    } catch {
      setSettingsError("Couldn't update automatic updates. Try again.");
    } finally {
      setSettingsPending(null);
    }
  };

  const handleCheckForUpdates = async () => {
    if (updateActionPending) return;
    setUpdateActionPending(true);
    setUpdateError(null);
    try {
      const status = await api.checkForUpdates();
      setUpdateStatus(status);
      if (status.state === "ready_to_restart") {
        setUpdateDismissedVersion(null);
      }
    } catch {
      setUpdateStatus((previous) => ({
        ...previous,
        state: "error",
        message: "Couldn't check for updates. Try again.",
      }));
    } finally {
      setUpdateActionPending(false);
    }
  };

  const handleInstallUpdate = async () => {
    if (updateActionPending) return;
    setUpdateActionPending(true);
    setUpdateError(null);
    try {
      await api.installUpdate();
    } catch (error) {
      setUpdateError(
        isCommandError(error) && error.message
          ? error.message
          : "Couldn't install the update. Try again.",
      );
    } finally {
      setUpdateActionPending(false);
    }
  };

  const handleDismissUpdatePrompt = () => {
    if (updateStatus.version) {
      setUpdateDismissedVersion(updateStatus.version);
    }
  };

  const handleQuit = async () => {
    if (settingsPending) return;
    setSettingsPending("quit");
    setSettingsError(null);
    try {
      const response = await api.requestQuit();
      if (response.warning) setQuitWarning(response.warning);
    } catch {
      setSettingsError("Couldn't quit TailCloud right now.");
    } finally {
      setSettingsPending(null);
    }
  };

  const handleQuitAnyway = () => {
    void api.confirmQuit().catch(() => {});
  };

  const handleNavigate = (section: HostSection) => {
    setAttachError(null);
    setSettingsError(null);
    if (section === "devices") {
      setScreen("devices");
      void refreshHosts(true);
    } else {
      setScreen(section);
    }
  };

  // ---- Host local Shared Folder view ---------------------------------------------------------

  const refreshHostFolder = async (folder: SharedFolder) => {
    const requestId = ++hostFolderRequestRef.current;
    setHostFolderLoading(true);
    setHostFolderError(null);
    try {
      const entries = await api.listHostFolder(folder.sharedFolderId);
      if (requestId !== hostFolderRequestRef.current) return;
      setHostFolderEntries(entries);
    } catch {
      if (requestId !== hostFolderRequestRef.current) return;
      setHostFolderError(
        "The folder may have moved or is no longer readable on this computer.",
      );
    } finally {
      if (requestId === hostFolderRequestRef.current) {
        setHostFolderLoading(false);
      }
    }
  };

  const refreshHostFolderLinks = async (
    folder: SharedFolder,
    showLoading = true,
  ) => {
    const requestId = ++hostFolderLinksRequestRef.current;
    if (showLoading) setHostFolderLinksLoading(true);
    setHostFolderLinksError(null);
    try {
      const links = await api.listShareLinks(folder.sharedFolderId);
      if (requestId !== hostFolderLinksRequestRef.current) return;
      setHostFolderLinks(links);
    } catch {
      if (requestId !== hostFolderLinksRequestRef.current) return;
      setHostFolderLinksError("Try again.");
    } finally {
      if (requestId === hostFolderLinksRequestRef.current) {
        setHostFolderLinksLoading(false);
      }
    }
  };

  const handleOpenFolder = (
    folder: SharedFolder,
    tab: "contents" | "links",
  ) => {
    setHostFolder(folder);
    setHostFolderTab(tab);
    setHostFolderEntries([]);
    setHostFolderError(null);
    setHostFolderLoading(false);
    setHostFolderLinks([]);
    setHostFolderLinksError(null);
    setHostFolderLinksLoading(false);
    setShareTarget(null);
    setEditTarget(null);
    setLogTarget(null);
    setRevokeTarget(null);
    setRevokeError(null);
    setDeleteLinkTarget(null);
    setDeleteLinkError(null);
    setScreen("host-folder");
    if (tab === "contents") void refreshHostFolder(folder);
    void refreshHostFolderLinks(folder, true);
  };

  const handleHostFolderTabChange = (tab: "contents" | "links") => {
    setHostFolderTab(tab);
    if (!hostFolder) return;
    if (tab === "contents") void refreshHostFolder(hostFolder);
    else void refreshHostFolderLinks(hostFolder, true);
  };

  const handleOpenShare = (entry: FileEntry) => {
    setShareTarget(entry);
  };

  const handleRevokeRequest = (link: ShareLink) => {
    setRevokeTarget(link);
    setRevokeError(null);
  };

  const handleRevokeConfirm = async () => {
    if (!revokeTarget || revokePending) return;
    setRevokePending(true);
    setRevokeError(null);
    try {
      await api.revokeShareLink(revokeTarget.id);
      setRevokeTarget(null);
      if (hostFolder) void refreshHostFolderLinks(hostFolder, false);
    } catch {
      setRevokeError("Couldn't revoke the Share Link. Try again.");
    } finally {
      setRevokePending(false);
    }
  };

  const handleDeleteLinkRequest = (link: ShareLink) => {
    setDeleteLinkTarget(link);
    setDeleteLinkError(null);
  };

  const handleDeleteLinkConfirm = async () => {
    if (!deleteLinkTarget || deleteLinkPending) return;
    setDeleteLinkPending(true);
    setDeleteLinkError(null);
    try {
      await api.deleteShareLink(deleteLinkTarget.id);
      const deletedId = deleteLinkTarget.id;
      setDeleteLinkTarget(null);
      if (logTarget?.id === deletedId) setLogTarget(null);
      if (hostFolder) void refreshHostFolderLinks(hostFolder, false);
    } catch {
      setDeleteLinkError("Couldn't delete the Share Link. Try again.");
    } finally {
      setDeleteLinkPending(false);
    }
  };

  // ---- Client browsing over Taildrive --------------------------------------------------------

  const loadClientShares = async (host: HostInfo, showLoading = true) => {
    const requestId = ++sharesRequestRef.current;
    if (!host.online) {
      setClientSharesLoading(false);
      setClientSharesError(null);
      return;
    }
    if (showLoading) setClientSharesLoading(true);
    setClientSharesError(null);
    try {
      const shares = await api.clientListShares(host.magicDnsName);
      if (requestId !== sharesRequestRef.current) return;
      const key = hostKey(host);
      const known = Array.from(
        new Set([...(knownSharesRef.current[key] ?? []), ...shares]),
      );
      knownSharesRef.current[key] = known;
      setClientShares(shares);
      setMissingShares(known.filter((share) => !shares.includes(share)));
    } catch (error) {
      if (requestId !== sharesRequestRef.current) return;
      setClientSharesError(toCommandError(error, "unreachable"));
    } finally {
      if (requestId === sharesRequestRef.current) {
        setClientSharesLoading(false);
      }
    }
  };

  const loadClientFolder = async (
    host: HostInfo,
    share: string,
    path: string[],
    showLoading = true,
  ) => {
    const requestId = ++folderRequestRef.current;
    if (!host.online) {
      setClientEntriesLoading(false);
      setClientError(null);
      return;
    }
    if (showLoading) setClientEntriesLoading(true);
    setClientError(null);
    try {
      const entries = await api.clientListFolder(host.magicDnsName, share, path);
      if (requestId !== folderRequestRef.current) return;
      setClientEntries(entries);
    } catch (error) {
      if (requestId !== folderRequestRef.current) return;
      setClientError(toCommandError(error, "unreachable"));
    } finally {
      if (requestId === folderRequestRef.current) {
        setClientEntriesLoading(false);
      }
    }
  };

  const loadClientRequests = async (
    host: HostInfo,
    showLoading = true,
  ) => {
    const requestId = ++clientRequestsRequestRef.current;
    if (!host.online) {
      setClientRequestsLoading(false);
      setClientRequestsError(null);
      return;
    }
    if (showLoading) setClientRequestsLoading(true);
    setClientRequestsError(null);
    try {
      const requests = await api.clientListLinkRequests(host.magicDnsName);
      if (requestId !== clientRequestsRequestRef.current) return;
      setClientRequests(requests);
    } catch (error) {
      if (requestId !== clientRequestsRequestRef.current) return;
      const mapped = toCommandError(error, "host_offline");
      if (mapped.code === "host_offline") {
        setClientRequestsError(
          "The Host is offline. My requests need TailCloud and Tailscale running on the Host.",
        );
      } else if (mapped.code === "forbidden") {
        setClientRequestsError(
          "Only members of this Tailnet can see Link Requests.",
        );
      } else {
        setClientRequestsError("Couldn't load My requests. Try again.");
      }
    } finally {
      if (requestId === clientRequestsRequestRef.current) {
        setClientRequestsLoading(false);
      }
    }
  };

  const handleOpenHost = (host: HostInfo) => {
    setSelectedHost(host);
    setClientShares([]);
    setMissingShares([]);
    setClientSharesError(null);
    setClientSharesLoading(false);
    setActiveShare(null);
    setClientPath([]);
    setClientEntries([]);
    setClientError(null);
    setClientUpload(null);
    setClientDownloadingName(null);
    setClientActionError(null);
    setClientUploadErrors([]);
    clientRequestsRequestRef.current += 1;
    setClientRequests([]);
    setClientRequestsLoading(false);
    setClientRequestsError(null);
    setRequestTarget(null);
    setScreen("client-folders");
    void loadClientShares(host, true);
  };

  const handleBackToDevices = () => {
    setScreen("devices");
    void refreshHosts(true);
  };

  const handleOpenClientShare = (share: string) => {
    const host = activeHost;
    if (!host) return;
    setActiveShare(share);
    setClientPath([]);
    setClientEntries([]);
    setClientError(null);
    setClientUpload(null);
    setClientDownloadingName(null);
    setClientActionError(null);
    setClientUploadErrors([]);
    clientRequestsRequestRef.current += 1;
    setClientRequests([]);
    setClientRequestsLoading(false);
    setClientRequestsError(null);
    setRequestTarget(null);
    setScreen("client-files");
    void loadClientFolder(host, share, [], true);
    void loadClientRequests(host, true);
  };

  const handleBackToClientFolders = () => {
    const host = activeHost;
    setNewFolderOpen(false);
    setNewFolderPending(false);
    setNewFolderError(null);
    setRenameTarget(null);
    setRenamePending(false);
    setRenameError(null);
    setDeleteTarget(null);
    setDeletePending(false);
    setDeleteError(null);
    setRequestTarget(null);
    setActiveShare(null);
    setClientPath([]);
    setClientEntries([]);
    setClientError(null);
    setClientUpload(null);
    setClientDownloadingName(null);
    setClientActionError(null);
    setClientUploadErrors([]);
    clientRequestsRequestRef.current += 1;
    setClientRequests([]);
    setClientRequestsLoading(false);
    setClientRequestsError(null);
    setScreen("client-folders");
    if (host) void loadClientShares(host, false);
  };

  const handleOpenClientFolder = (entry: FileEntry) => {
    const host = activeHost;
    if (!host || !activeShare || !entry.isDir) return;
    const nextPath = [...clientPath, entry.name];
    setClientPath(nextPath);
    setClientEntries([]);
    setClientError(null);
    setClientActionError(null);
    setClientUploadErrors([]);
    setClientDownloadingName(null);
    void loadClientFolder(host, activeShare, nextPath, true);
  };

  const handleNavigateClientPath = (path: string[]) => {
    const host = activeHost;
    if (!host || !activeShare) return;
    setClientPath(path);
    setClientEntries([]);
    setClientError(null);
    setClientActionError(null);
    setClientUploadErrors([]);
    setClientDownloadingName(null);
    void loadClientFolder(host, activeShare, path, true);
  };

  const handleClientRetry = async () => {
    const current = activeHost;
    if (!current) return;
    if (!current.online) {
      const next = await refreshHosts(false);
      const updated = next?.find((item) => isSameHost(item, current));
      if (!updated) return;
      setSelectedHost(updated);
      if (!updated.online) return;
      if (screen === "client-files" && activeShare) {
        void loadClientFolder(updated, activeShare, clientPath, true);
        void loadClientRequests(updated, true);
      } else {
        void loadClientShares(updated, true);
      }
      return;
    }
    if (screen === "client-files" && activeShare) {
      void loadClientFolder(current, activeShare, clientPath, true);
      void loadClientRequests(current, true);
    } else {
      void loadClientShares(current, true);
    }
  };

  const uploadClientPaths = async (
    host: HostInfo,
    share: string,
    path: string[],
    selected: string[],
  ) => {
    const failures: string[] = [];
    for (let index = 0; index < selected.length; index += 1) {
      const localPath = selected[index];
      const name = folderNameFromPath(localPath);
      setClientUpload({ current: index + 1, total: selected.length, name });
      try {
        await api.clientUploadFile(
          host.magicDnsName,
          share,
          path,
          localPath,
        );
      } catch {
        failures.push(`Couldn't upload ${name}. Try again.`);
      }
    }
    setClientUpload(null);
    setClientUploadErrors(failures);
    void loadClientFolder(host, share, path, true);
  };

  const clientUploadReady = (): HostInfo | null => {
    const host = activeHost;
    if (
      !host ||
      !activeShare ||
      !host.online ||
      clientEntriesLoading ||
      clientUpload !== null ||
      clientDownloadingName !== null
    ) {
      return null;
    }
    return host;
  };

  const handleClientUpload = async () => {
    const host = clientUploadReady();
    if (!host || !activeShare) return;
    setClientActionError(null);
    setClientUploadErrors([]);
    let selected: string[];
    try {
      selected = await api.pickUploadFiles();
    } catch {
      setClientActionError("Couldn't open the file picker. Try again.");
      return;
    }
    if (!selected || selected.length === 0) return;
    await uploadClientPaths(host, activeShare, clientPath, selected);
  };

  const handleUploadSharedFiles = async () => {
    const host = clientUploadReady();
    if (!host || !activeShare || sharedFiles.length === 0) return;
    const files = sharedFiles;
    setSharedFiles([]);
    setClientActionError(null);
    setClientUploadErrors([]);
    await uploadClientPaths(host, activeShare, clientPath, files);
  };

  const handleClientDownload = async (entry: FileEntry) => {
    const host = activeHost;
    if (
      !host ||
      !activeShare ||
      entry.isDir ||
      clientUpload !== null ||
      clientDownloadingName !== null
    ) {
      return;
    }
    setClientActionError(null);
    setClientDownloadingName(entry.name);
    try {
      await api.clientDownloadFile(
        host.magicDnsName,
        activeShare,
        clientPath,
        entry.name,
      );
    } catch (error) {
      if (isCommandError(error) && error.code === "open_failed") {
        setClientActionError(`Downloaded ${entry.name}, but couldn't open it.`);
      } else {
        setClientActionError(`Couldn't download ${entry.name}. Try again.`);
      }
    } finally {
      setClientDownloadingName(null);
    }
  };

  const openNewFolderDialog = () => {
    setNewFolderError(null);
    setNewFolderOpen(true);
  };

  const handleNewFolderConfirm = async (name: string) => {
    const host = activeHost;
    if (!host || !activeShare || newFolderPending) return;
    setNewFolderPending(true);
    setNewFolderError(null);
    try {
      await api.clientCreateFolder(host.magicDnsName, activeShare, clientPath, name);
      setNewFolderOpen(false);
      void loadClientFolder(host, activeShare, clientPath, true);
    } catch (error) {
      setNewFolderError(
        hostConflictOr(error, "Couldn't create that folder. Try again."),
      );
    } finally {
      setNewFolderPending(false);
    }
  };

  const handleRenameConfirm = async (newName: string) => {
    const host = activeHost;
    const target = renameTarget;
    if (!host || !activeShare || !target || renamePending) return;
    setRenamePending(true);
    setRenameError(null);
    try {
      await api.clientRenameItem(
        host.magicDnsName,
        activeShare,
        clientPath,
        target.name,
        newName,
      );
      setRenameTarget(null);
      void loadClientFolder(host, activeShare, clientPath, true);
    } catch (error) {
      setRenameError(
        hostConflictOr(error, "Couldn't rename that item. Try again."),
      );
    } finally {
      setRenamePending(false);
    }
  };

  const handleDeleteConfirm = async () => {
    const host = activeHost;
    const target = deleteTarget;
    if (!host || !activeShare || !target || deletePending) return;
    setDeletePending(true);
    setDeleteError(null);
    try {
      await api.clientDeleteItem(
        host.magicDnsName,
        activeShare,
        clientPath,
        target.name,
      );
      setDeleteTarget(null);
      void loadClientFolder(host, activeShare, clientPath, true);
    } catch {
      setDeleteError("Couldn't delete that item. Try again.");
    } finally {
      setDeletePending(false);
    }
  };

  if (screen === "loading") {
    return <main className="onboard-screen" aria-busy="true" />;
  }

  if (screen === "welcome") {
    return <WelcomeScreen onGetStarted={handleGetStarted} busy={checkingTailscale} />;
  }

  if (screen === "tailscale-required") {
    return (
      <TailscaleRequiredScreen
        notRunning={tailscaleState === "not_running"}
        checking={checkingTailscale}
        recheckFailed={tailscaleRecheckFailed}
        onRecheck={handleRecheckTailscale}
        onOpenDownload={handleOpenDownload}
      />
    );
  }

  if (screen === "attach") {
    return (
      <AttachScreen
        onChoose={handleChooseFolder}
        onNotNow={handleNotNow}
        attachingFolderName={attachingFolderName}
        error={attachError}
        busy={readinessBusy || attachingFolderName !== null}
      />
    );
  }

  if (screen === "policy" && policy) {
    return (
      <PolicyStepScreen
        requirement={policy}
        checking={policyChecking}
        recheckFailed={policyRecheckFailed}
        onCopy={handleCopySnippet}
        onOpenAdmin={handleOpenAdmin}
        onRecheck={handlePolicyRecheck}
      />
    );
  }

  if (screen === "port-busy") {
    return (
      <PortBusyScreen
        checking={portBusyChecking}
        recheckFailed={portBusyFailed}
        onRecheck={handlePortBusyRecheck}
      />
    );
  }

  const host = activeHost;
  const hostBusy = readinessBusy || attachingFolderName !== null;
  const clientFilesBusy =
    clientEntriesLoading ||
    clientUpload !== null ||
    clientDownloadingName !== null;
  const clientFilesLocked =
    !host || !activeShare || !host.online || clientError !== null;

  const section: HostSection =
    screen === "devices" ||
    screen === "client-folders" ||
    screen === "client-files"
      ? "devices"
      : screen === "settings"
        ? "settings"
        : "home";

  let header: ReactNode = <h1 className="header-title">Home</h1>;
  let headerActions: ReactNode = null;

  if (screen === "devices") {
    header = (
      <h1 className="header-title">
        {platform === "mobile" ? "Hosts" : "Devices"}
      </h1>
    );
    headerActions = (
      <button
        type="button"
        className="btn btn-outline btn-sm"
        onClick={() => void refreshHosts(true)}
        disabled={hostsLoading}
      >
        Refresh
      </button>
    );
  } else if (screen === "settings") {
    header = <h1 className="header-title">Settings</h1>;
  } else if (screen === "host-folder" && hostFolder) {
    header = (
      <div className="header-breadcrumb">
        <button
          type="button"
          className="btn btn-ghost btn-sm crumb-back"
          onClick={() => setScreen("home")}
        >
          ← Home
        </button>
        <span className="crumb-sep" aria-hidden="true">
          /
        </span>
        <h1 className="header-title">{hostFolder.name}</h1>
      </div>
    );
    headerActions =
      hostFolderTab === "contents" ? (
        <>
          <button
            type="button"
            className="btn btn-outline btn-sm"
            onClick={() => handleHostFolderTabChange("links")}
          >
            Links
          </button>
          <button
            type="button"
            className="btn btn-ghost btn-sm"
            onClick={() => handleRemoveRequest(hostFolder)}
          >
            Remove folder
          </button>
        </>
      ) : (
        <button
          type="button"
          className="btn btn-primary btn-sm"
          onClick={() => handleHostFolderTabChange("contents")}
        >
          Share a file or folder
        </button>
      );
  } else if (screen === "client-folders" && host) {
    header = (
      <div className="header-breadcrumb">
        <button
          type="button"
          className="btn btn-ghost btn-sm crumb-back"
          onClick={handleBackToDevices}
        >
          ← Devices
        </button>
        <span className="crumb-sep" aria-hidden="true">
          /
        </span>
        <h1 className="header-title">{host.displayName}</h1>
        <span className={`badge ${host.online ? "ok" : ""}`}>
          {host.online ? "Online" : "Offline"}
        </span>
      </div>
    );
    headerActions = (
      <button
        type="button"
        className="btn btn-outline btn-sm"
        onClick={() => void handleClientRetry()}
        disabled={clientSharesLoading}
      >
        Refresh
      </button>
    );
  } else if (screen === "client-files" && host && activeShare) {
    header = (
      <div className="header-breadcrumb">
        <button
          type="button"
          className="btn btn-ghost btn-sm crumb-back"
          onClick={handleBackToClientFolders}
        >
          ← {host.displayName}
        </button>
        <span className="crumb-sep" aria-hidden="true">
          /
        </span>
        <h1 className="header-title">{humanShareLabel(activeShare)}</h1>
      </div>
    );
    headerActions = (
      <>
        <button
          type="button"
          className="btn btn-outline btn-sm"
          onClick={() => void handleClientUpload()}
          disabled={clientFilesBusy || clientFilesLocked}
        >
          Upload
        </button>
        <button
          type="button"
          className="btn btn-primary btn-sm"
          onClick={openNewFolderDialog}
          disabled={clientFilesBusy || clientFilesLocked}
        >
          New folder
        </button>
        <button
          type="button"
          className="btn btn-ghost btn-sm"
          onClick={() => void handleClientRetry()}
          disabled={clientFilesBusy}
        >
          Refresh
        </button>
      </>
    );
  } else if (screen === "home") {
    header = <h1 className="header-title">Home</h1>;
    headerActions = (
      <button
        type="button"
        className="btn btn-primary"
        onClick={handleChooseFolder}
        disabled={hostBusy}
      >
        Attach a folder
      </button>
    );
  }

  const dialogFolderName =
    clientPath.length > 0
      ? clientPath[clientPath.length - 1]
      : activeShare
        ? humanShareLabel(activeShare)
        : "";

  return (
    <>
      <Shell
        section={section}
        folderCount={folders.length}
        hostCount={hosts.length}
        tailscaleAvailable={tailscaleAvailable}
        tailscaleMissing={tailscaleState === "missing"}
        onOpenDownload={handleOpenDownload}
        onNavigate={handleNavigate}
        onRecheckTailscale={handleHomeRecheckTailscale}
        header={header}
        actions={headerActions}
        mobile={platform === "mobile"}
      >
        {screen === "devices" ? (
          platform === "mobile" ? (
            <MobileHostsScreen
              hosts={hosts}
              loading={hostsLoading}
              listenerError={mobileListenerError}
              onRefresh={() => void refreshHosts(true)}
              onOpenHost={handleOpenHost}
              onConfirmNodeChange={handleConfirmNodeChange}
              onRejectNodeChange={handleRejectNodeChange}
            />
          ) : (
            <DevicesScreen
              hosts={hosts}
              loading={hostsLoading}
              tailscaleAvailable={tailscaleAvailable}
              onRefresh={() => void refreshHosts(true)}
              onRecheckTailscale={handleHomeRecheckTailscale}
              onOpenHost={handleOpenHost}
            />
          )
        ) : screen === "settings" ? (
          <SettingsScreen
            settings={settings}
            pending={settingsPending}
            error={settingsError}
            updateStatus={updateStatus}
            updatePending={updateActionPending}
            updateError={updateError}
            onToggleLaunchAtLogin={handleToggleLaunchAtLogin}
            onToggleAlerts={handleToggleAlerts}
            onToggleAutoUpdate={handleToggleAutoUpdate}
            onCheckForUpdates={() => void handleCheckForUpdates()}
            onInstallUpdate={() => void handleInstallUpdate()}
            onQuit={handleQuit}
          />
        ) : screen === "host-folder" && hostFolder ? (
          <HostFolderScreen
            folder={hostFolder}
            tab={hostFolderTab}
            entries={hostFolderEntries}
            loading={hostFolderLoading}
            error={hostFolderError}
            links={hostFolderLinks}
            linksLoading={hostFolderLinksLoading}
            linksError={hostFolderLinksError}
            nowSeconds={nowSeconds}
            onTabChange={handleHostFolderTabChange}
            onRetry={() => void refreshHostFolder(hostFolder)}
            onRetryLinks={() => void refreshHostFolderLinks(hostFolder, true)}
            onShare={handleOpenShare}
            onCopyLink={(url) => api.copyText(url)}
            onEditLink={(link) => setEditTarget(link)}
            onLogLink={(link) => setLogTarget(link)}
            onRevokeLink={handleRevokeRequest}
            onDeleteLink={handleDeleteLinkRequest}
            onGoToContents={() => handleHostFolderTabChange("contents")}
          />
        ) : screen === "client-folders" && host ? (
          <ClientFoldersScreen
            host={host}
            shares={clientShares}
            missingShares={missingShares}
            loading={clientSharesLoading}
            error={clientSharesError}
            onRetry={() => void handleClientRetry()}
            onBackToDevices={handleBackToDevices}
            onOpenShare={handleOpenClientShare}
            onCopySnippet={handleCopySnippet}
            onOpenAdmin={handleOpenAdmin}
          />
        ) : screen === "client-files" && host && activeShare ? (
          <ClientFilesScreen
            host={host}
            share={activeShare}
            path={clientPath}
            entries={clientEntries}
            loading={clientEntriesLoading}
            error={clientError}
            upload={clientUpload}
            downloadingName={clientDownloadingName}
            actionError={clientActionError}
            uploadErrors={clientUploadErrors}
            requests={clientRequests}
            requestsLoading={clientRequestsLoading}
            requestsError={clientRequestsError}
            nowSeconds={nowSeconds}
            sharedFiles={sharedFiles}
            onUploadSharedFiles={() => void handleUploadSharedFiles()}
            onDismissSharedFiles={() => setSharedFiles([])}
            onRetry={() => void handleClientRetry()}
            onUpload={() => void handleClientUpload()}
            onNewFolder={openNewFolderDialog}
            onDownload={(entry) => void handleClientDownload(entry)}
            onShare={(entry) => setRequestTarget(entry)}
            onRefreshRequests={() => void loadClientRequests(host, true)}
            onCopyLink={(url) => api.copyText(url)}
            onRename={(entry) => {
              setRenameError(null);
              setRenameTarget(entry);
            }}
            onDelete={(entry) => {
              setDeleteError(null);
              setDeleteTarget(entry);
            }}
            onOpenFolder={handleOpenClientFolder}
            onNavigatePath={handleNavigateClientPath}
            onBackToHost={handleBackToClientFolders}
            onCopySnippet={handleCopySnippet}
            onOpenAdmin={handleOpenAdmin}
          />
        ) : (
          <HomeScreen
            folders={folders}
            hosts={hosts}
            onAttach={handleChooseFolder}
            onRemove={handleRemoveRequest}
            onOpenFolder={handleOpenFolder}
            onOpenHost={handleOpenHost}
            attachingFolderName={attachingFolderName}
            attachError={attachError}
            attachBusy={hostBusy}
          />
        )}
      </Shell>

      {removeTarget ? (
        <RemoveFolderDialog
          folder={removeTarget}
          pending={removePending}
          error={removeError}
          onCancel={() => {
            if (!removePending) {
              setRemoveTarget(null);
              setRemoveError(null);
            }
          }}
          onConfirm={handleRemoveConfirm}
        />
      ) : null}

      {quitWarning ? (
        <QuitWarningDialog
          warning={quitWarning}
          onKeepRunning={() => setQuitWarning(null)}
          onQuitAnyway={handleQuitAnyway}
        />
      ) : null}

      {updateStatus.state === "ready_to_restart" &&
      updateStatus.version &&
      updateDismissedVersion !== updateStatus.version ? (
        <UpdateRestartDialog
          status={updateStatus}
          pending={updateActionPending}
          error={updateError}
          onRestart={() => void handleInstallUpdate()}
          onLater={handleDismissUpdatePrompt}
        />
      ) : null}

      {shareTarget && hostFolder ? (
        <ShareFlow
          folder={hostFolder}
          entry={shareTarget}
          onClose={() => setShareTarget(null)}
          onCreated={() => {
            if (hostFolder) void refreshHostFolderLinks(hostFolder, false);
          }}
          onOpenLinks={() => {
            setShareTarget(null);
            handleHostFolderTabChange("links");
          }}
        />
      ) : null}

      {revokeTarget ? (
        <RevokeLinkDialog
          link={revokeTarget}
          pending={revokePending}
          error={revokeError}
          onCancel={() => {
            if (!revokePending) {
              setRevokeTarget(null);
              setRevokeError(null);
            }
          }}
          onConfirm={() => void handleRevokeConfirm()}
        />
      ) : null}

      {editTarget ? (
        <EditLinkDialog
          link={editTarget}
          onCancel={() => setEditTarget(null)}
          onUpdated={() => {
            setEditTarget(null);
            if (hostFolder) void refreshHostFolderLinks(hostFolder, false);
          }}
        />
      ) : null}

      {logTarget ? (
        <LinkLogDialog
          key={logTarget.id}
          link={logTarget}
          onClose={() => setLogTarget(null)}
          onCleared={() => {
            if (hostFolder) void refreshHostFolderLinks(hostFolder, false);
          }}
        />
      ) : null}

      {deleteLinkTarget ? (
        <DeleteLinkDialog
          link={deleteLinkTarget}
          pending={deleteLinkPending}
          error={deleteLinkError}
          onCancel={() => {
            if (!deleteLinkPending) {
              setDeleteLinkTarget(null);
              setDeleteLinkError(null);
            }
          }}
          onConfirm={() => void handleDeleteLinkConfirm()}
        />
      ) : null}

      {requestTarget && host && activeShare ? (
        <RequestLinkDialog
          key={`${host.nodeId}:${activeShare}:${clientPath.join("/")}:${requestTarget.name}`}
          host={host}
          share={activeShare}
          path={clientPath}
          entry={requestTarget}
          onClose={() => setRequestTarget(null)}
          onGranted={() => {
            if (host) void loadClientRequests(host, false);
          }}
        />
      ) : null}

      {newFolderOpen && host && activeShare ? (
        <NewFolderDialog
          folder={dialogFolderName}
          host={host.displayName}
          pending={newFolderPending}
          error={newFolderError}
          onCancel={() => {
            if (!newFolderPending) {
              setNewFolderOpen(false);
              setNewFolderError(null);
            }
          }}
          onConfirm={(name) => void handleNewFolderConfirm(name)}
        />
      ) : null}

      {renameTarget && host && activeShare ? (
        <RenameDialog
          entryName={renameTarget.name}
          isDir={renameTarget.isDir}
          folder={dialogFolderName}
          pending={renamePending}
          error={renameError}
          onCancel={() => {
            if (!renamePending) {
              setRenameTarget(null);
              setRenameError(null);
            }
          }}
          onConfirm={(name) => void handleRenameConfirm(name)}
        />
      ) : null}

      {deleteTarget && host && activeShare ? (
        <DeleteEntryDialog
          entryName={deleteTarget.name}
          pending={deletePending}
          error={deleteError}
          onCancel={() => {
            if (!deletePending) {
              setDeleteTarget(null);
              setDeleteError(null);
            }
          }}
          onConfirm={() => void handleDeleteConfirm()}
        />
      ) : null}
    </>
  );
}
