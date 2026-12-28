import type { Settings } from "../lib/bridge";

interface SettingsScreenProps {
  settings: Settings;
  pending: string | null;
  error: string | null;
  onToggleLaunchAtLogin: (enabled: boolean) => void;
  onToggleAlerts: (enabled: boolean) => void;
  onQuit: () => void;
}

export function SettingsScreen({
  settings,
  pending,
  error,
  onToggleLaunchAtLogin,
  onToggleAlerts,
  onQuit,
}: SettingsScreenProps) {
  const launchPending = pending === "launch";
  const alertsPending = pending === "alerts";
  const quitPending = pending === "quit";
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
