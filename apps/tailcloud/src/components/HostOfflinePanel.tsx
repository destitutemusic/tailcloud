interface HostOfflinePanelProps {
  hostName: string;
  lastSeen: string;
  scope?: "folders" | "folder";
  onRetry: () => void;
}

export function HostOfflinePanel({
  hostName,
  lastSeen,
  scope = "folders",
  onRetry,
}: HostOfflinePanelProps) {
  const subject = scope === "folder" ? "this folder" : "its Shared Folders";
  return (
    <div className="empty">
      <div className="empty-title">{hostName} is offline</div>
      <div className="empty-body">
        Last seen {lastSeen}. Files aren&apos;t cached offline, so {subject}{" "}
        can&apos;t be browsed right now.
      </div>
      <button type="button" className="btn btn-outline" onClick={onRetry}>
        Retry
      </button>
    </div>
  );
}
