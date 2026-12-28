import type { HostInfo } from "../lib/bridge";
import { HostsList } from "./HostsList";

interface DevicesScreenProps {
  hosts: HostInfo[];
  loading: boolean;
  tailscaleAvailable: boolean;
  onRefresh: () => void;
  onRecheckTailscale: () => void;
  onOpenHost: (host: HostInfo) => void;
}

export function DevicesScreen({
  hosts,
  loading,
  tailscaleAvailable,
  onRefresh,
  onRecheckTailscale,
  onOpenHost,
}: DevicesScreenProps) {
  if (!tailscaleAvailable) {
    return (
      <div className="empty">
        <div className="empty-title">Devices unavailable</div>
        <div className="empty-body">
          Start Tailscale to discover Hosts and reach their Shared Folders.
        </div>
        <button
          type="button"
          className="btn btn-primary"
          onClick={onRecheckTailscale}
        >
          Recheck
        </button>
      </div>
    );
  }

  return (
    <>
      {loading ? (
        <div
          className="status-line"
          role="status"
          style={{ marginTop: 0, marginBottom: 18 }}
        >
          <span className="dot warn" />
          Looking for Hosts on your Tailnet…
        </div>
      ) : null}

      {!loading && hosts.length === 0 ? (
        <div className="empty">
          <div className="empty-title">No Hosts found</div>
          <div className="empty-body">
            TailCloud finds Hosts automatically on your Tailnet. If none
            appear, check that Tailscale ACLs or a firewall aren&apos;t
            blocking port 47800.
          </div>
          <button type="button" className="btn btn-outline" onClick={onRefresh}>
            Refresh
          </button>
        </div>
      ) : null}

      {hosts.length > 0 ? (
        <section className="section-block" aria-label="Hosts on your Tailnet">
          <div className="sect-head">
            <h2>Hosts on your Tailnet</h2>
            <span className="meta">{hosts.length} FOUND</span>
          </div>
          <HostsList hosts={hosts} onOpen={onOpenHost} />
        </section>
      ) : null}

      <p className="note-line" style={{ marginTop: 14 }}>
        Browsing needs the Host reachable. Files are not cached offline.
      </p>
    </>
  );
}
