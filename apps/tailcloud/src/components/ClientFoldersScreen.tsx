import type { CommandError, HostInfo } from "../lib/bridge";
import { formatLastSeen, humanShareLabel } from "../lib/files";
import { AccessDeniedPanel } from "./AccessDeniedPanel";
import { HostOfflinePanel } from "./HostOfflinePanel";
import { FolderIcon } from "./icons";
import { TaildriveUnreachablePanel } from "./TaildriveUnreachablePanel";

interface ClientFoldersScreenProps {
  host: HostInfo;
  shares: string[];
  missingShares: string[];
  loading: boolean;
  error: CommandError | null;
  onRetry: () => void;
  onBackToDevices: () => void;
  onOpenShare: (share: string) => void;
  onCopySnippet: () => void;
  onOpenAdmin: () => void;
}

export function ClientFoldersScreen({
  host,
  shares,
  missingShares,
  loading,
  error,
  onRetry,
  onBackToDevices,
  onOpenShare,
  onCopySnippet,
  onOpenAdmin,
}: ClientFoldersScreenProps) {
  if (!host.online) {
    return (
      <HostOfflinePanel
        hostName={host.displayName}
        lastSeen={formatLastSeen(host.lastSeen)}
        onRetry={onRetry}
      />
    );
  }

  if (error?.code === "access_denied") {
    return (
      <AccessDeniedPanel
        onRetry={onRetry}
        onBackToDevices={onBackToDevices}
        onCopySnippet={onCopySnippet}
        onOpenAdmin={onOpenAdmin}
      />
    );
  }

  if (error) {
    return <TaildriveUnreachablePanel onRetry={onRetry} />;
  }

  if (loading && shares.length === 0 && missingShares.length === 0) {
    return (
      <div className="status-line" role="status" style={{ marginTop: 0 }}>
        <span className="dot warn" />
        Loading Shared Folders…
      </div>
    );
  }

  if (!loading && shares.length === 0 && missingShares.length === 0) {
    return (
      <div className="empty">
        <div className="empty-title">This Host has no Shared Folders yet.</div>
      </div>
    );
  }

  return (
    <>
      {loading ? (
        <div className="status-line" role="status" style={{ marginTop: 0 }}>
          <span className="dot warn" />
          Loading Shared Folders…
        </div>
      ) : null}
      {shares.length > 0 ? (
        <section
          className="section-block"
          aria-label="Shared folders on this Host"
        >
          <div className="sect-head">
            <h2>Shared folders</h2>
            <span className="meta">{shares.length} ON THIS HOST</span>
          </div>
          <div className="rows">
            {shares.map((share) => (
              <div className="row" key={share}>
                <div className="r-main">
                  <div className="r-title">
                    <FolderIcon />
                    {humanShareLabel(share)}
                  </div>
                  <div className="r-sub">Taildrive share: {share}</div>
                </div>
                <div className="r-end">
                  <button
                    type="button"
                    className="btn btn-outline btn-sm"
                    onClick={() => onOpenShare(share)}
                  >
                    Open
                  </button>
                </div>
              </div>
            ))}
          </div>
        </section>
      ) : null}
      {missingShares.length > 0 ? (
        <section
          className="section-block"
          aria-label="Unavailable Shared Folders"
        >
          <div className="sect-head">
            <h2>Unavailable</h2>
            <span className="meta">MISSING SHARE</span>
          </div>
          <div className="rows">
            {missingShares.map((share) => (
              <div className="row unavail" key={share}>
                <div className="r-main">
                  <div className="r-title">
                    <FolderIcon />
                    {humanShareLabel(share)}
                  </div>
                  <div className="r-sub">
                    This folder&apos;s Taildrive share is missing on the Host.
                    It is not removed automatically.
                  </div>
                </div>
                <div className="r-end">
                  <span className="badge bad">Unavailable</span>
                </div>
              </div>
            ))}
          </div>
        </section>
      ) : null}
    </>
  );
}
