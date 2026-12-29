import { useEffect, useState } from "react";
import { api, type LinkEvent, type ShareLink } from "../lib/bridge";
import {
  completionLabel,
  eventLabel,
  eventSourceLabel,
  formatActivityTime,
  formatBytes,
  linkTitle,
} from "../lib/links";
import { Dialog } from "./Dialog";

interface LinkLogDialogProps {
  link: ShareLink;
  onClose: () => void;
  onCleared: () => void;
}

export function LinkLogDialog({ link, onClose, onCleared }: LinkLogDialogProps) {
  const titleId = "link-log-title";
  const [events, setEvents] = useState<LinkEvent[]>([]);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState(false);
  const [confirmingClear, setConfirmingClear] = useState(false);
  const [clearing, setClearing] = useState(false);
  const [clearError, setClearError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    api
      .listLinkEvents(link.id)
      .then((list) => {
        if (cancelled) return;
        setEvents(list);
        setLoadError(false);
      })
      .catch(() => {
        if (!cancelled) setLoadError(true);
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [link.id]);

  const handleRetry = () => {
    setLoading(true);
    setLoadError(false);
    api
      .listLinkEvents(link.id)
      .then((list) => {
        setEvents(list);
        setLoadError(false);
      })
      .catch(() => setLoadError(true))
      .finally(() => setLoading(false));
  };

  const handleClear = async () => {
    if (clearing) return;
    setClearing(true);
    setClearError(null);
    try {
      await api.clearLinkEvents(link.id);
      setEvents([]);
      setConfirmingClear(false);
      onCleared();
    } catch {
      setClearError("Couldn't clear the activity log. Try again.");
    } finally {
      setClearing(false);
    }
  };

  if (confirmingClear) {
    return (
      <Dialog
        titleId={titleId}
        danger
        onEscape={clearing ? undefined : () => setConfirmingClear(false)}
      >
        <h2 id={titleId} className="dialog-title">
          Clear this activity log?
        </h2>
        <p className="dialog-body">
          This removes every logged event for this Share Link. New activity is
          logged normally, and this cannot be undone.
        </p>
        <p className="note-line" style={{ marginTop: 8 }}>
          {linkTitle(link)}
        </p>
        {clearing ? (
          <div className="status-line" role="status">
            <span className="dot warn" />
            Clearing activity log…
          </div>
        ) : null}
        {clearError ? (
          <div className="error-line" role="alert">
            {clearError}
          </div>
        ) : null}
        <div className="d-actions">
          <button
            type="button"
            className="btn btn-outline"
            onClick={() => setConfirmingClear(false)}
            disabled={clearing}
            autoFocus
          >
            Cancel
          </button>
          <button
            type="button"
            className="btn btn-danger"
            onClick={() => void handleClear()}
            disabled={clearing}
          >
            Clear log
          </button>
        </div>
      </Dialog>
    );
  }

  return (
    <Dialog titleId={titleId} onEscape={onClose}>
      <h2 id={titleId} className="dialog-title">
        Activity log
      </h2>
      <p className="dialog-body">
        {linkTitle(link)} · {link.target}
      </p>
      <div style={{ marginTop: 14, maxHeight: 300, overflow: "auto" }}>
        {loading ? (
          <div className="status-line" role="status" style={{ marginTop: 0 }}>
            <span className="dot warn" />
            Loading activity log…
          </div>
        ) : loadError ? (
          <div className="inline-panel bad" role="alert">
            <span className="b-tag">Activity log</span>
            <span className="b-msg">
              <strong>Couldn&apos;t load the activity log</strong>
            </span>
            <button
              type="button"
              className="btn btn-outline btn-sm"
              onClick={handleRetry}
            >
              Retry
            </button>
          </div>
        ) : events.length === 0 ? (
          <p className="note-line">No activity yet.</p>
        ) : (
          <table className="file-table log-table">
            <thead>
              <tr>
                <th>Time</th>
                <th>Event</th>
                <th>File / folder</th>
                <th>Size</th>
                <th>Completed</th>
                <th>Recipient / caller</th>
              </tr>
            </thead>
            <tbody>
              {events.map((event) => (
                <tr key={event.id}>
                  <td className="mono">{formatActivityTime(event.timestamp)}</td>
                  <td>{eventLabel(event.event)}</td>
                  <td>{event.name ?? "—"}</td>
                  <td className="mono">
                    {event.sizeBytes === null ? "—" : formatBytes(event.sizeBytes)}
                  </td>
                  <td>{completionLabel(event.completed)}</td>
                  <td className="mono">{eventSourceLabel(event)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>
      <div className="d-actions">
        <button type="button" className="btn btn-outline" onClick={onClose}>
          Close
        </button>
        {!loading && !loadError && events.length > 0 ? (
          <button
            type="button"
            className="btn btn-danger"
            onClick={() => {
              setClearError(null);
              setConfirmingClear(true);
            }}
          >
            Clear log
          </button>
        ) : null}
      </div>
    </Dialog>
  );
}
