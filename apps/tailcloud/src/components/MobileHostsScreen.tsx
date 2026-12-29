import { useState } from "react";
import type { HostInfo } from "../lib/bridge";
import { formatLastSeen } from "../lib/files";
import { Dialog } from "./Dialog";

interface MobileHostsScreenProps {
  hosts: HostInfo[];
  loading: boolean;
  listenerError?: string | null;
  onRefresh: () => void;
  onOpenHost: (host: HostInfo) => void;
  onConfirmNodeChange: (host: HostInfo) => Promise<void>;
  onRejectNodeChange: (host: HostInfo) => Promise<void>;
}

export function MobileHostsScreen({
  hosts,
  loading,
  listenerError,
  onRefresh,
  onOpenHost,
  onConfirmNodeChange,
  onRejectNodeChange,
}: MobileHostsScreenProps) {
  const [resolving, setResolving] = useState(false);
  const [dialogError, setDialogError] = useState<string | null>(null);
  const pendingHost = hosts.find((host) => Boolean(host.pendingNodeId)) ?? null;

  const resolveChange = async (confirm: boolean) => {
    if (!pendingHost || resolving) return;
    setResolving(true);
    setDialogError(null);
    try {
      if (confirm) {
        await onConfirmNodeChange(pendingHost);
      } else {
        await onRejectNodeChange(pendingHost);
      }
    } catch {
      setDialogError("Couldn't save that choice. Try again.");
    } finally {
      setResolving(false);
    }
  };

  return (
    <>
      {listenerError ? (
        <div className="inline-panel bad" role="alert">
          <span className="b-tag">Discovery</span>
          <span className="b-msg">
            <strong>Host discovery couldn&apos;t start</strong>
            <br />
            <span className="muted">{listenerError}</span>
          </span>
        </div>
      ) : null}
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
          <div className="empty-title">No hosts found</div>
          <div className="empty-body">
            TailCloud finds Hosts while this app is open. If none appear, check
            that Tailscale ACLs or a firewall aren&apos;t blocking port 47800.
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
          <div className="host-rows" role="list">
            {hosts.map((host) => (
              <div
                key={host.magicDnsName}
                className={`host-row ${host.online ? "" : "offline"}`}
                role="listitem"
                aria-label={host.displayName}
              >
                <span
                  className={`dot ${host.online ? "" : "off"}`}
                  aria-hidden="true"
                />
                <div className="host-main">
                  <div className="host-title">
                    {host.displayName}{" "}
                    <span className={`badge ${host.online ? "ok" : ""}`}>
                      {host.online ? "Online" : "Offline"}
                    </span>
                    {host.pendingNodeId ? (
                      <span className="badge warn">Identity check</span>
                    ) : null}
                  </div>
                  <div className="host-sub">
                    {host.magicDnsName}
                    {!host.online && host.lastSeen !== null
                      ? ` · last seen ${formatLastSeen(host.lastSeen)}`
                      : ""}
                  </div>
                </div>
                <div className="host-end">
                  <button
                    type="button"
                    className="btn btn-outline btn-sm"
                    onClick={() => onOpenHost(host)}
                    disabled={!host.online || Boolean(host.pendingNodeId)}
                  >
                    Open
                  </button>
                </div>
              </div>
            ))}
          </div>
        </section>
      ) : null}
      <p className="note-line" style={{ marginTop: 14 }}>
        Browsing needs the Host reachable. Files are not cached offline.
      </p>

      {pendingHost ? (
        <Dialog titleId="host-identity-changed-title">
          <h2 id="host-identity-changed-title" className="dialog-title">
            Host identity changed
          </h2>
          <p className="dialog-body">
            {pendingHost.displayName} ({pendingHost.magicDnsName}) is presenting
            a different TailCloud identity than before. Only continue if you
            trust this Host.
          </p>
          {resolving ? (
            <div className="status-line" role="status">
              <span className="dot warn" />
              Saving…
            </div>
          ) : null}
          {dialogError ? (
            <div className="error-line" role="alert">
              {dialogError}
            </div>
          ) : null}
          <div className="d-actions">
            <button
              type="button"
              className="btn btn-outline"
              onClick={() => void resolveChange(false)}
              disabled={resolving}
              autoFocus
            >
              Don&apos;t connect
            </button>
            <button
              type="button"
              className="btn btn-primary"
              onClick={() => void resolveChange(true)}
              disabled={resolving}
            >
              Trust this Host
            </button>
          </div>
        </Dialog>
      ) : null}
    </>
  );
}
