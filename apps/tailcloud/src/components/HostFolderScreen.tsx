import type { FileEntry, ShareLink, SharedFolder } from "../lib/bridge";
import { liveLinkStatus } from "../lib/links";
import { FileTable } from "./FileTable";
import { LinkRequestSettings } from "./LinkRequestSettings";
import { LinksTab } from "./LinksTab";

interface HostFolderScreenProps {
  folder: SharedFolder;
  tab: "contents" | "links";
  entries: FileEntry[];
  loading: boolean;
  error: string | null;
  links: ShareLink[];
  linksLoading: boolean;
  linksError: string | null;
  nowSeconds: number;
  onTabChange: (tab: "contents" | "links") => void;
  onRetry: () => void;
  onRetryLinks: () => void;
  onShare: (entry: FileEntry) => void;
  onCopyLink: (url: string) => Promise<void> | void;
  onEditLink: (link: ShareLink) => void;
  onLogLink: (link: ShareLink) => void;
  onRevokeLink: (link: ShareLink) => void;
  onDeleteLink: (link: ShareLink) => void;
  onGoToContents: () => void;
}

export function HostFolderScreen({
  folder,
  tab,
  entries,
  loading,
  error,
  links,
  linksLoading,
  linksError,
  nowSeconds,
  onTabChange,
  onRetry,
  onRetryLinks,
  onShare,
  onCopyLink,
  onEditLink,
  onLogLink,
  onRevokeLink,
  onDeleteLink,
  onGoToContents,
}: HostFolderScreenProps) {
  const activeLinkCount = links.filter(
    (link) => liveLinkStatus(link, nowSeconds) === "active",
  ).length;

  return (
    <>
      {folder.available === false ? (
        <div className="inline-panel bad" role="alert">
          <span className="b-tag">Missing share</span>
          <span className="b-msg">
            <strong>Unavailable</strong>
            <br />
            <span className="muted">
              This folder&apos;s Taildrive share is missing on the Host. It is
              not removed automatically.
            </span>
          </span>
        </div>
      ) : null}
      <div className="tabs" role="tablist" aria-label="Shared Folder view">
        <button
          type="button"
          role="tab"
          aria-selected={tab === "contents"}
          className={`tab ${tab === "contents" ? "active" : ""}`}
          onClick={() => onTabChange("contents")}
        >
          Contents
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={tab === "links"}
          className={`tab ${tab === "links" ? "active" : ""}`}
          onClick={() => onTabChange("links")}
        >
          Links <span className="badge">{activeLinkCount}</span>
        </button>
      </div>

      {tab === "links" ? (
        <>
          <LinksTab
            links={links}
            nowSeconds={nowSeconds}
            loading={linksLoading}
            error={linksError}
            onRetry={onRetryLinks}
            onCopy={onCopyLink}
            onEdit={onEditLink}
            onLog={onLogLink}
            onRevoke={onRevokeLink}
            onDelete={onDeleteLink}
            onGoToContents={onGoToContents}
          />
          <LinkRequestSettings
            key={folder.sharedFolderId}
            sharedFolderId={folder.sharedFolderId}
          />
        </>
      ) : (
        <>
          <p className="note-line" style={{ marginBottom: 14 }}>
            <span className="mono">{folder.path}</span> · Taildrive:{" "}
            <span className="mono">{folder.sharedFolderId}</span> · Shared
            directly from this computer. Changes here happen on disk.
          </p>
          {loading ? (
            <div className="status-line" role="status" style={{ marginTop: 0 }}>
              <span className="dot warn" />
              Reading folder…
            </div>
          ) : null}
          {error ? (
            <div className="inline-panel bad" role="alert">
              <span className="b-tag">Folder</span>
              <span className="b-msg">
                <strong>Couldn&apos;t read this folder</strong>
                <br />
                <span className="muted">{error}</span>
              </span>
              <button
                type="button"
                className="btn btn-outline btn-sm"
                onClick={onRetry}
              >
                Retry
              </button>
            </div>
          ) : null}
          {!loading && !error && entries.length === 0 ? (
            <div className="empty">
              <div className="empty-title">This folder is empty</div>
              <div className="empty-body">
                Add files on this computer, or upload them from a Client on your
                Tailnet.
              </div>
            </div>
          ) : null}
          {entries.length > 0 ? (
            <FileTable
              entries={entries}
              renderInlineActions={(entry) => (
                <button
                  type="button"
                  className="btn btn-primary btn-sm"
                  onClick={() => onShare(entry)}
                >
                  Share
                </button>
              )}
            />
          ) : null}
        </>
      )}
    </>
  );
}
