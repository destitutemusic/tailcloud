import { useEffect, useRef, useState } from "react";
import type { ShareLink } from "../lib/bridge";
import {
  formatActivityTime,
  formatLinkExpiry,
  linkTargetLabel,
  linkTitle,
  liveLinkStatus,
  permissionLabel,
  statusBadgeClass,
  statusLabel,
} from "../lib/links";

interface LinksTabProps {
  links: ShareLink[];
  nowSeconds: number;
  loading: boolean;
  error: string | null;
  onRetry: () => void;
  onCopy: (url: string) => Promise<void> | void;
  onEdit: (link: ShareLink) => void;
  onLog: (link: ShareLink) => void;
  onRevoke: (link: ShareLink) => void;
  onDelete: (link: ShareLink) => void;
  onGoToContents: () => void;
}

export function LinksTab({
  links,
  nowSeconds,
  loading,
  error,
  onRetry,
  onCopy,
  onEdit,
  onLog,
  onRevoke,
  onDelete,
  onGoToContents,
}: LinksTabProps) {
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [copiedMessage, setCopiedMessage] = useState("");
  const timerRef = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (timerRef.current !== null) window.clearTimeout(timerRef.current);
    };
  }, []);

  const handleCopy = async (link: ShareLink) => {
    if (!link.url) return;
    try {
      await onCopy(link.url);
    } catch {
      return;
    }
    setCopiedId(link.id);
    setCopiedMessage("Copied to clipboard");
    if (timerRef.current !== null) window.clearTimeout(timerRef.current);
    timerRef.current = window.setTimeout(() => {
      setCopiedId(null);
      setCopiedMessage("");
    }, 1200);
  };

  if (error) {
    return (
      <div className="inline-panel bad" role="alert">
        <span className="b-tag">Share Links</span>
        <span className="b-msg">
          <strong>Couldn&apos;t load Share Links</strong>
          <br />
          <span className="muted">{error}</span>
        </span>
        <button type="button" className="btn btn-outline btn-sm" onClick={onRetry}>
          Retry
        </button>
      </div>
    );
  }

  if (loading && links.length === 0) {
    return (
      <div className="status-line" role="status" style={{ marginTop: 0 }}>
        <span className="dot warn" />
        Loading Share Links…
      </div>
    );
  }

  if (links.length === 0) {
    return (
      <>
        <div className="empty">
          <div className="empty-title">No Share Links yet</div>
          <div className="empty-body">
            Share a file or folder from the Contents tab to send it to someone
            outside your Tailnet.
          </div>
          <button
            type="button"
            className="btn btn-primary"
            onClick={onGoToContents}
          >
            Go to Contents
          </button>
        </div>
        <div className="callout">
          <span>
            <strong>Share Links only work while this Host is online.</strong> A
            link is active until it expires or you revoke it.
          </span>
        </div>
      </>
    );
  }

  return (
    <>
      {loading ? (
        <div className="status-line" role="status" style={{ marginTop: 0 }}>
          <span className="dot warn" />
          Loading Share Links…
        </div>
      ) : null}
      <table className="file-table links-table">
        <thead>
          <tr>
            <th>Link</th>
            <th>Permission</th>
            <th className="num">Expiry</th>
            <th>Status</th>
            <th>Last activity</th>
            <th className="num">Actions</th>
          </tr>
        </thead>
        <tbody>
          {links.map((link) => {
            const hasLabel = Boolean(link.label?.trim());
            const status = liveLinkStatus(link, nowSeconds);
            return (
              <tr key={link.id}>
                <td>
                  <div className="r-title">{linkTitle(link)}</div>
                  {hasLabel ? (
                    <div className="r-sub">{linkTargetLabel(link)}</div>
                  ) : null}
                  {link.passwordSet ? (
                    <div className="r-sub">Password protected</div>
                  ) : null}
                  {link.kind === "drop" ? (
                    <div className="r-sub">Untrusted uploads</div>
                  ) : null}
                  {link.requestedBy ? (
                    <div className="r-sub">Requested by {link.requestedBy}</div>
                  ) : null}
                </td>
                <td>{permissionLabel(link.kind)}</td>
                <td className="num">{formatLinkExpiry(link, nowSeconds)}</td>
                <td>
                  <span className={statusBadgeClass(status)}>
                    {statusLabel(status)}
                  </span>
                </td>
                <td>
                  {link.lastActivityAt === null ? (
                    <span className="muted">No activity yet</span>
                  ) : (
                    <span className="mono">
                      {formatActivityTime(link.lastActivityAt)}
                    </span>
                  )}
                </td>
                <td className="num">
                  <span className="link-actions">
                    <button
                      type="button"
                      className="btn btn-outline btn-sm"
                      onClick={() => void handleCopy(link)}
                      disabled={!link.url}
                    >
                      {copiedId === link.id ? "Copied" : "Copy"}
                    </button>
                    <button
                      type="button"
                      className="btn btn-ghost btn-sm"
                      onClick={() => onEdit(link)}
                    >
                      Edit
                    </button>
                    <button
                      type="button"
                      className="btn btn-ghost btn-sm"
                      onClick={() => onLog(link)}
                    >
                      Log
                    </button>
                    {status !== "revoked" ? (
                      <button
                        type="button"
                        className="btn btn-ghost btn-sm"
                        onClick={() => onRevoke(link)}
                      >
                        Revoke
                      </button>
                    ) : null}
                    <button
                      type="button"
                      className="btn btn-ghost btn-sm"
                      onClick={() => onDelete(link)}
                    >
                      Delete
                    </button>
                  </span>
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
      <div className="copied" role="status">
        {copiedMessage}
      </div>
      <div className="callout">
        <span>
          <strong>Share Links only work while this Host is online.</strong>{" "}
          Revocation is permanent; the same &quot;This link is no longer
          available.&quot; page is shown for revoked, expired and unknown
          links.
        </span>
      </div>
    </>
  );
}
