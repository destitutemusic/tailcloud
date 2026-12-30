import type { Settings, UpdateStatus } from "../lib/bridge";

interface SettingsScreenProps {
  settings: Settings;
  pending: string | null;
  error: string | null;
  updateStatus: UpdateStatus;
  updatePending: boolean;
  updateError: string | null;
  onToggleLaunchAtLogin: (enabled: boolean) => void;
  onToggleAlerts: (enabled: boolean) => void;
  onToggleAutoUpdate: (enabled: boolean) => void;
  onCheckForUpdates: () => void;
  onInstallUpdate: () => void;
  onQuit: () => void;
}

function updateStatusText(status: UpdateStatus): string {
  switch (status.state) {
    case "checking":
      return "Checking for updates…";
    case "downloading":
      return `Downloading TailCloud ${status.version ?? ""}…`.trim();
    case "ready_to_restart":
      return `TailCloud ${status.version ?? ""} is ready. Restart to finish updating.`.trim();
    case "up_to_date":
      return status.currentVersion
        ? `TailCloud ${status.currentVersion} is up to date.`
        : "TailCloud is up to date.";
    case "error":
      return status.message ?? "Couldn't check for updates. Try again.";
    case "idle":
    default:
      return "Updates check automatically when TailCloud starts.";
  }
}

export function SettingsScreen({
  settings,
  pending,
  error,
  updateStatus,
  updatePending,
  updateError,
  onToggleLaunchAtLogin,
  onToggleAlerts,
  onToggleAutoUpdate,
  onCheckForUpdates,
  onInstallUpdate,
  onQuit,
}: SettingsScreenProps) {
  const launchPending = pending === "launch";
  const alertsPending = pending === "alerts";
  const updatesPending = pending === "updates";
  const quitPending = pending === "quit";
  const updateBusy =
    updatePending ||
    updateStatus.state === "checking" ||
    updateStatus.state === "downloading";
  return (
    <>
      <div className="card">
        <div className="setting">
          <div className="s-text">
            <div className="s-title">Launch at login</div>
            <div className="s-sub">
              Keeps this Host reachable after you sign in.
            </div>
          </div>
          <button
            type="button"
            role="switch"
            aria-label="Launch at login"
            aria-checked={settings.launchAtLogin}
            className={`toggle ${settings.launchAtLogin ? "" : "off"}`}
            onClick={() => onToggleLaunchAtLogin(!settings.launchAtLogin)}
            disabled={launchPending}
          />
        </div>
        <div className="setting">
          <div className="s-text">
            <div className="s-title">Desktop alerts</div>
            <div className="s-sub">
              Alerts when a Share Link is used or a Link Request is granted.
            </div>
          </div>
          <button
            type="button"
            role="switch"
            aria-label="Desktop alerts"
            aria-checked={settings.alertsEnabled}
            className={`toggle ${settings.alertsEnabled ? "" : "off"}`}
            onClick={() => onToggleAlerts(!settings.alertsEnabled)}
            disabled={alertsPending}
          />
        </div>
        <div className="setting">
          <div className="s-text">
            <div className="s-title">Tray behaviour</div>
            <div className="s-sub">
              Closing the window keeps TailCloud running in the tray/menu bar.
              Quit from the tray stops this Host.
            </div>
          </div>
          <span className="badge ok">On</span>
        </div>
        <div className="setting">
          <div className="s-text">
            <div className="s-title">Automatic updates</div>
            <div className="s-sub">
              Checks for updates at startup and periodically, downloads verified
              updates and asks before restarting.
            </div>
          </div>
          <button
            type="button"
            role="switch"
            aria-label="Automatic updates"
            aria-checked={settings.autoUpdateEnabled}
            className={`toggle ${settings.autoUpdateEnabled ? "" : "off"}`}
            onClick={() => onToggleAutoUpdate(!settings.autoUpdateEnabled)}
            disabled={updatesPending}
          />
        </div>
        <div className="setting">
          <div className="s-text">
            <div className="s-title">Updates</div>
            <div
              className="s-sub"
              role={updateStatus.state === "error" ? "alert" : "status"}
              aria-live="polite"
            >
              {updateStatusText(updateStatus)}
            </div>
            {updateError ? (
              <div className="error-line" role="alert">
                {updateError}
              </div>
            ) : null}
          </div>
          <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
            {updateStatus.state === "ready_to_restart" ? (
              <button
                type="button"
                className="btn btn-primary btn-sm"
                onClick={onInstallUpdate}
                disabled={updateBusy}
              >
                {updatePending ? "Restarting…" : "Restart to update"}
              </button>
            ) : null}
            <button
              type="button"
              className="btn btn-outline btn-sm"
              onClick={onCheckForUpdates}
              disabled={updateBusy}
            >
              Check for updates
            </button>
          </div>
        </div>
      </div>
      {error ? (
        <div className="error-line" role="alert">
          {error}
        </div>
      ) : null}
      <div className="settings-footer">
        <p className="note-line">
          No accounts. No telemetry. Your files stay on this computer.
        </p>
        <button
          type="button"
          className="btn btn-outline btn-sm"
          onClick={onQuit}
          disabled={quitPending}
        >
          Quit TailCloud
        </button>
      </div>
    </>
  );
}
