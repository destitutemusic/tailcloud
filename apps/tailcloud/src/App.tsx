import { useEffect, useState } from "react";
import { AttachScreen } from "./components/AttachScreen";
import { DevicesScreen } from "./components/DevicesScreen";
import { HomeScreen } from "./components/HomeScreen";
import { PolicyStepScreen, type PolicyRequirement } from "./components/PolicyStepScreen";
import { PortBusyScreen } from "./components/PortBusyScreen";
import { QuitWarningDialog } from "./components/QuitWarningDialog";
import { RemoveFolderDialog } from "./components/RemoveFolderDialog";
import { SettingsScreen } from "./components/SettingsScreen";
import { Shell, type HostSection } from "./components/Shell";
import { TailscaleRequiredScreen } from "./components/TailscaleRequiredScreen";
import { WelcomeScreen } from "./components/WelcomeScreen";
import {
  api,
  isCommandError,
  type HostInfo,
  type QuitWarning,
  type Readiness,
  type Settings,
  type SharedFolder,
  type TailscaleCheck,
} from "./lib/bridge";
import {
  ADMIN_POLICY_URL,
  ATTACH_ERROR_COPY,
  POLICY_SNIPPET,
  REMOVE_ERROR_COPY,
  TAILSCALE_DOWNLOAD_URL,
} from "./lib/constants";

type Screen =
  | "loading"
  | "welcome"
  | "tailscale-required"
  | "attach"
  | "policy"
  | "port-busy"
  | "home"
  | "devices"
  | "settings";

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

export default function App() {
  const [screen, setScreen] = useState<Screen>("loading");
  const [folders, setFolders] = useState<SharedFolder[]>([]);
  const [settings, setSettings] = useState<Settings>({
    launchAtLogin: true,
    alertsEnabled: true,
  });
  const [hosts, setHosts] = useState<HostInfo[]>([]);
  const [hostsLoading, setHostsLoading] = useState(false);
  const [portBusyChecking, setPortBusyChecking] = useState(false);
  const [portBusyFailed, setPortBusyFailed] = useState(false);

  const [tailscaleAvailable, setTailscaleAvailable] = useState(false);
  const [tailscaleState, setTailscaleState] = useState("missing");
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

  const refreshHosts = async (showLoading: boolean) => {
    if (showLoading) setHostsLoading(true);
    try {
      const next = await api.discoverHosts();
      setHosts(next);
    } catch {
      // Keep the previous list if discovery could not run right now.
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
        setFolders(data.folders);
        setSettings(data.settings);
        setTailscaleAvailable(data.tailscaleAvailable);
        setTailscaleState(data.tailscaleAvailable ? "connected" : "missing");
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
    const timer = window.setInterval(() => {
      void api
        .discoverHosts()
        .then((next) => setHosts(next))
        .catch(() => {});
    }, 30_000);
    return () => window.clearInterval(timer);
  }, [loaded]);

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

  const hostBusy = readinessBusy || attachingFolderName !== null;
  const section: HostSection =
    screen === "devices" ? "devices" : screen === "settings" ? "settings" : "home";
  const title =
    screen === "devices" ? "Devices" : screen === "settings" ? "Settings" : "Home";
  const headerActions =
    screen === "devices" ? (
      <button
        type="button"
        className="btn btn-outline btn-sm"
        onClick={() => void refreshHosts(true)}
        disabled={hostsLoading}
      >
        Refresh
      </button>
    ) : screen === "settings" ? null : (
      <button
        type="button"
        className="btn btn-primary"
        onClick={handleChooseFolder}
        disabled={hostBusy}
      >
        Attach a folder
      </button>
    );

  return (
    <>
      <Shell
        section={section}
        folderCount={folders.length}
        hostCount={hosts.length}
        tailscaleAvailable={tailscaleAvailable}
        onNavigate={handleNavigate}
        onRecheckTailscale={handleHomeRecheckTailscale}
        title={title}
        actions={headerActions}
      >
        {screen === "devices" ? (
          <DevicesScreen
            hosts={hosts}
            loading={hostsLoading}
            onRefresh={() => void refreshHosts(true)}
          />
        ) : screen === "settings" ? (
          <SettingsScreen
            settings={settings}
            pending={settingsPending}
            error={settingsError}
            onToggleLaunchAtLogin={handleToggleLaunchAtLogin}
            onToggleAlerts={handleToggleAlerts}
            onQuit={handleQuit}
          />
        ) : (
          <HomeScreen
            folders={folders}
            hosts={hosts}
            onAttach={handleChooseFolder}
            onRemove={handleRemoveRequest}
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
    </>
  );
}
