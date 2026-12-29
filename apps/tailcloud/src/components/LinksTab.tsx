import { useEffect, useRef, useState } from "react";
import type { ShareLink } from "../lib/bridge";
import {
  formatLinkExpiry,
  linkTargetLabel,
  linkTitle,
  permissionLabel,
  statusBadgeClass,
  statusLabel,
} from "../lib/links";

interface LinksTabProps {
  links: ShareLink[];
  loading: boolean;
  error: string | null;
  onRetry: () => void;
  onCopy: (url: string) => Promise<void> | void;
  onPassword: (link: ShareLink) => void;
  onRevoke: (link: ShareLink) => void;
  onGoToContents: () => void;
}

const RESERVED_ROWS = [
  {
    title: "Edit label / expiry / password",
    badge: "Later · #26",
    sub: "Per-link activity log, desktop alerts, link deletion and clearing the log",
  },
  {
    title: "Per-folder Link Request settings",
    badge: "Later · #26",
    sub: "Off by default; when enabled: Download only, max expiry 7 days, password not required",
  },
  {
    title: "Client Link Requests & My requests",
    badge: "Later · #27",
    sub: "Allowed options only; granted links appear here with a LoginName-attributed log entry",
  },
];

export function LinksTab({
  links,
  loading,
  error,
  onRetry,
  onCopy,
  onPassword,
  onRevoke,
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
        <section
          className="section-block"
          style={{ marginTop: 26, marginBottom: 0 }}
          aria-label="Reserved for later tickets"
        >
          <div className="sect-head">
            <h2>Reserved for later tickets</h2>
            <span className="meta">NOT IN #23</span>
          </div>
          <div className="rows">
            {RESERVED_ROWS.map((row) => (
              <div className="row" key={row.title}>
                <div className="r-main">
                  <div className="r-title">
                    {row.title} <span className="badge slice">{row.badge}</span>
                  </div>
                  <div className="r-sub">{row.sub}</div>
                </div>
              </div>
            ))}
          </div>
        </section>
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
            <th className="num">Actions</th>
          </tr>
        </thead>
        <tbody>
          {links.map((link) => {
            const hasLabel = Boolean(link.label?.trim());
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
                </td>
                <td>{permissionLabel(link.kind)}</td>
                <td className="num">{formatLinkExpiry(link)}</td>
                <td>
                  <span className={statusBadgeClass(link.status)}>
                    {statusLabel(link.status)}
                  </span>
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
                    {link.status === "active" ? (
                      <button
                        type="button"
                        className="btn btn-ghost btn-sm"
                        onClick={() => onPassword(link)}
                      >
                        Password
                      </button>
                    ) : null}
                    {link.status === "active" ? (
                      <button
                        type="button"
                        className="btn btn-ghost btn-sm"
                        onClick={() => onRevoke(link)}
                      >
                        Revoke
                      </button>
                    ) : null}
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
