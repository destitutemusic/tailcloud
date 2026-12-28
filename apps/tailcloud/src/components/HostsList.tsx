import type { HostInfo } from "../lib/bridge";

function formatLastSeen(
  lastSeen: number | null,
  nowSeconds = Math.floor(Date.now() / 1000),
): string {
  if (lastSeen === null) return "unknown";
  const diff = Math.max(0, nowSeconds - lastSeen);
  if (diff < 60) return "just now";
  if (diff < 3600) {
    const minutes = Math.floor(diff / 60);
    return `${minutes} minute${minutes === 1 ? "" : "s"} ago`;
  }
  if (diff < 86_400) {
    const hours = Math.floor(diff / 3600);
    return `${hours} hour${hours === 1 ? "" : "s"} ago`;
  }
  const days = Math.floor(diff / 86_400);
  return `${days} day${days === 1 ? "" : "s"} ago`;
}

interface HostsListProps {
  hosts: HostInfo[];
}

/** Discovered Host rows shared by Devices and Home's Other hosts section. */
export function HostsList({ hosts }: HostsListProps) {
  return (
    <div className="host-rows" role="list">
      {hosts.map((host) =>
        host.online ? (
          <div
            key={host.nodeId || host.magicDnsName}
            className="host-row"
            role="listitem"
            aria-label={host.displayName}
          >
            <span className="dot" aria-hidden="true" />
            <div className="host-main">
              <div className="host-title">
                {host.displayName} <span className="badge ok">Online</span>
              </div>
              <div className="host-sub">discovered automatically</div>
            </div>
            <div className="host-end">
              <button
                type="button"
                className="btn btn-outline btn-sm"
                disabled
                title="Browsing arrives with the Taildrive client"
              >
                Open
              </button>
            </div>
          </div>
        ) : (
          <div
            key={host.nodeId || host.magicDnsName}
            className="host-row offline"
            role="listitem"
            aria-label={host.displayName}
          >
            <span className="dot off" aria-hidden="true" />
            <div className="host-main">
              <div className="host-title">
                {host.displayName} <span className="badge">Offline</span>
              </div>
              <div className="host-sub">
                Offline · last seen {formatLastSeen(host.lastSeen)}
              </div>
            </div>
            <div className="host-end">
              <span className="badge">Unreachable</span>
            </div>
          </div>
        ),
      )}
    </div>
  );
}
