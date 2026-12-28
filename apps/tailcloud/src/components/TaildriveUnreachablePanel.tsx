interface TaildriveUnreachablePanelProps {
  onRetry: () => void;
}

export function TaildriveUnreachablePanel({
  onRetry,
}: TaildriveUnreachablePanelProps) {
  return (
    <>
      <div className="inline-panel bad" role="alert">
        <span className="b-tag">Taildrive</span>
        <span className="b-msg">
          <strong>Taildrive is unreachable</strong>
          <br />
          <span className="muted">
            TailCloud couldn&apos;t reach Taildrive on this Device. No fallback
            transport is used.
          </span>
        </span>
        <button
          type="button"
          className="btn btn-outline btn-sm"
          onClick={onRetry}
        >
          Retry
        </button>
      </div>
      <div className="empty">
        <div className="empty-title">Shared folders can&apos;t be loaded</div>
        <div className="empty-body">
          Check that Tailscale is connected on both Devices and that Taildrive
          policy attributes are active.
        </div>
      </div>
    </>
  );
}
