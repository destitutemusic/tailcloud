import type { ReactNode } from "react";

export type HostSection = "home" | "devices" | "settings";

interface ShellProps {
  section: HostSection;
  folderCount: number;
  hostCount: number;
  tailscaleAvailable: boolean;
  tailscaleMissing?: boolean;
  onOpenDownload?: () => void;
  onNavigate: (section: HostSection) => void;
  onRecheckTailscale: () => void;
  title?: string;
  header?: ReactNode;
  actions?: ReactNode;
  mobile?: boolean;
  children: ReactNode;
}

export function Shell({
  section,
  folderCount,
  hostCount,
  tailscaleAvailable,
  tailscaleMissing = false,
  onOpenDownload,
  onNavigate,
  onRecheckTailscale,
  title,
  header,
  actions,
  mobile = false,
  children,
}: ShellProps) {
  if (mobile) {
    return (
      <div className="shell mobile-shell">
        <div className="main">
          <header className="header mobile-header">
            {header ?? <h1 className="header-title">{title}</h1>}
            {actions ? (
              <div className="header-actions">{actions}</div>
            ) : null}
          </header>
          <div className="content mobile-content">{children}</div>
        </div>
      </div>
    );
  }

  const hasFolders = folderCount > 0;
  const homeLabel = hasFolders ? "Home" : "Shared folders";

  const homeItem = (
    <button
      type="button"
      className={`rail-item ${section === "home" ? "active" : ""}`}
      onClick={() => onNavigate("home")}
      aria-current={section === "home" ? "page" : undefined}
    >
      <span aria-hidden="true">▤</span> {homeLabel}
      {folderCount > 0 ? <span className="count">{folderCount}</span> : null}
    </button>
  );
  const settingsItem = (
    <button
      type="button"
      className={`rail-item ${section === "settings" ? "active" : ""}`}
      onClick={() => onNavigate("settings")}
      aria-current={section === "settings" ? "page" : undefined}
    >
      <span aria-hidden="true">⚙</span> Settings
    </button>
  );
  const devicesItem = (
    <button
      type="button"
      className={`rail-item ${section === "devices" ? "active" : ""}`}
      onClick={() => onNavigate("devices")}
      aria-current={section === "devices" ? "page" : undefined}
    >
      <span aria-hidden="true">◫</span> Devices
      {hostCount > 0 ? <span className="count">{hostCount}</span> : null}
    </button>
  );

  return (
    <div className="shell">
      <aside className="rail" aria-label="TailCloud navigation">
        <div className="brand">
          <span className="brand-mark" aria-hidden="true" />
          <span className="brand-name">TailCloud</span>
        </div>
        {hasFolders ? (
          <>
            <div className="rail-label">This Host</div>
            {homeItem}
            {settingsItem}
            <div className="rail-label spaced">Tailnet</div>
            {devicesItem}
          </>
        ) : (
          <>
            <div className="rail-label">Tailnet</div>
            {devicesItem}
            <div className="rail-label spaced">This Device</div>
            {homeItem}
            {settingsItem}
          </>
        )}
        <div className="rail-foot">
          <div className="status">
            <span className={`dot ${tailscaleAvailable ? "" : "bad"}`} />
            {tailscaleAvailable ? "Tailscale connected" : "Tailscale off"}
          </div>
          <div>Closing the window keeps TailCloud in the tray.</div>
        </div>
      </aside>
      <div className="main">
        <header className="header">
          {header ?? <h1 className="header-title">{title}</h1>}
          {actions ? <div className="header-actions">{actions}</div> : null}
        </header>
        {!tailscaleAvailable ? (
          <div className="banner bad" role="status">
            <span className="b-tag">Tailscale off</span>
            <span className="b-msg">
              Tailscale is off. Start Tailscale to reach your Tailnet and
              create Share Links.
            </span>
            {tailscaleMissing && onOpenDownload ? (
              <button
                type="button"
                className="btn btn-outline btn-sm"
                onClick={onOpenDownload}
              >
                Open tailscale.com/download
              </button>
            ) : null}
            <button
              type="button"
              className="btn btn-outline btn-sm"
              onClick={onRecheckTailscale}
            >
              Recheck
            </button>
          </div>
        ) : null}
        <div className="content">{children}</div>
      </div>
    </div>
  );
}
