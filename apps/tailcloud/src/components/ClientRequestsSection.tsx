import { useEffect, useRef, useState } from "react";
import type { LinkRequestItem } from "../lib/bridge";
import {
  formatIsoLinkExpiry,
  permissionLabel,
  statusBadgeClass,
  statusLabel,
} from "../lib/links";

interface ClientRequestsSectionProps {
  requests: LinkRequestItem[];
  loading: boolean;
  error: string | null;
  nowSeconds: number;
  onRefresh: () => void;
  onCopy: (url: string) => Promise<void> | void;
}

export function ClientRequestsSection({
  requests,
  loading,
  error,
  nowSeconds,
  onRefresh,
  onCopy,
}: ClientRequestsSectionProps) {
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [copiedMessage, setCopiedMessage] = useState("");
  const timerRef = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (timerRef.current !== null) window.clearTimeout(timerRef.current);
    };
  }, []);

  const handleCopy = async (request: LinkRequestItem) => {
    const url = request.shareLink.url;
    if (!url) return;
    try {
      await onCopy(url);
    } catch {
      return;
    }
    setCopiedId(request.id);
    setCopiedMessage("Copied to clipboard");
    if (timerRef.current !== null) window.clearTimeout(timerRef.current);
    timerRef.current = window.setTimeout(() => {
      setCopiedId(null);
      setCopiedMessage("");
    }, 1200);
  };

  return (
    <section
      className="section-block client-requests"
      aria-label="My requests"
      style={{ marginTop: 26, marginBottom: 0 }}
    >
      <div className="sect-head">
        <h2>My requests</h2>
        <span className="meta">FOR THIS SHARED FOLDER</span>
        <button
          type="button"
          className="btn btn-outline btn-sm"
          style={{ marginLeft: "auto" }}
          onClick={onRefresh}
          disabled={loading}
        >
          Refresh
        </button>
      </div>
      {loading && requests.length === 0 ? (
        <div className="status-line" role="status" style={{ marginTop: 0 }}>
          <span className="dot warn" />
          Loading My requests…
        </div>
      ) : null}
      {error ? (
        <div className="inline-panel bad" role="alert">
          <span className="b-tag">My requests</span>
          <span className="b-msg">
            <strong>Couldn&apos;t load My requests</strong>
            <br />
            <span className="muted">{error}</span>
          </span>
          <button
            type="button"
            className="btn btn-outline btn-sm"
            onClick={onRefresh}
          >
            Retry
          </button>
        </div>
      ) : null}
      {!error && !loading && requests.length === 0 ? (
        <p className="note-line">
          No Link Requests yet. Use Share on a file or folder to request a
          Download or Drop Link from this Host.
        </p>
      ) : null}
      {requests.length > 0 ? (
        <>
          <table className="file-table requests-table">
            <thead>
              <tr>
                <th>Link</th>
                <th>Status</th>
                <th className="num">Expiry</th>
                <th className="num">Actions</th>
              </tr>
            </thead>
            <tbody>
              {requests.map((request) => {
                const url = request.shareLink.url;
                const targetLabel =
                  request.kind === "drop" &&
                  !request.target.endsWith("/")
                    ? `${request.target}/`
                    : request.target;
                return (
                  <tr key={request.id}>
                    <td>
                      <div className="r-title">{targetLabel}</div>
                      <div className="r-sub">
                        {permissionLabel(request.kind)}
                        {request.passwordSet ? " · Password protected" : ""}
                      </div>
                      {request.status === "active" && !url ? (
                        <div className="r-sub">
                          The Host hasn&apos;t made this link ready to copy yet.
                        </div>
                      ) : null}
                    </td>
                    <td>
                      <span className={statusBadgeClass(request.status)}>
                        {statusLabel(request.status)}
                      </span>
                    </td>
                    <td className="num">
                      {formatIsoLinkExpiry(request.expiresAt, nowSeconds)}
                    </td>
                    <td className="num">
                      <button
                        type="button"
                        className="btn btn-outline btn-sm"
                        onClick={() => void handleCopy(request)}
                        disabled={!url}
                        title={
                          url
                            ? undefined
                            : "The Host hasn't made this link ready to copy yet."
                        }
                      >
                        {copiedId === request.id ? "Copied" : "Copy"}
                      </button>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
          <div className="copied" role="status">
            {copiedMessage}
          </div>
        </>
      ) : null}
    </section>
  );
}
