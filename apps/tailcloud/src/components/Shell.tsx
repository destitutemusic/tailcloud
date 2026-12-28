import type { ReactNode } from "react";

export type HostSection = "home" | "settings";

interface ShellProps {
  section: HostSection;
  folderCount: number;
  tailscaleAvailable: boolean;
  onNavigate: (section: HostSection) => void;
  onRecheckTailscale: () => void;
  title: string;
  actions?: ReactNode;
  children: ReactNode;
}

export function Shell({
  section,
  folderCount,
  tailscaleAvailable,
  onNavigate,
  onRecheckTailscale,
  title,
  actions,
  children,
}: ShellProps) {
  return (
    <div className="shell">
      <aside className="rail" aria-label="TailCloud navigation">
        <div className="brand">
          <span className="brand-mark" aria-hidden="true" />
          <span className="brand-name">TailCloud</span>
        </div>
        <div className="rail-label">This Host</div>
        <button
          type="button"
          className={`rail-item ${section === "home" ? "active" : ""}`}
          onClick={() => onNavigate("home")}
          aria-current={section === "home" ? "page" : undefined}
        >
          <span aria-hidden="true">▤</span> Home
          {folderCount > 0 ? <span className="count">{folderCount}</span> : null}
        </button>
        <button
          type="button"
          className={`rail-item ${section === "settings" ? "active" : ""}`}
          onClick={() => onNavigate("settings")}
          aria-current={section === "settings" ? "page" : undefined}
        >
          <span aria-hidden="true">⚙</span> Settings
        </button>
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
          <h1 className="header-title">{title}</h1>
          {actions ? <div className="header-actions">{actions}</div> : null}
        </header>
        {!tailscaleAvailable ? (
          <div className="banner bad" role="status">
            <span className="b-tag">Tailscale off</span>
            <span className="b-msg">
              Tailscale is off. Start Tailscale to reach your Tailnet.
            </span>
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
