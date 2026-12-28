import type { HostInfo } from "../lib/bridge";
import { formatLastSeen } from "../lib/files";

interface HostsListProps {
  hosts: HostInfo[];
  onOpen?: (host: HostInfo) => void;
}

/** Discovered Host rows shared by Devices and Home's Other hosts section. */
export function HostsList({ hosts, onOpen }: HostsListProps) {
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
                onClick={() => onOpen?.(host)}
                disabled={!onOpen}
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
              <button
                type="button"
                className="btn btn-outline btn-sm"
                onClick={() => onOpen?.(host)}
                disabled={!onOpen}
              >
                Open
              </button>
            </div>
          </div>
        ),
      )}
    </div>
  );
}
