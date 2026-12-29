import type {
  CommandError,
  FileEntry,
  HostInfo,
  LinkRequestItem,
} from "../lib/bridge";
import { formatLastSeen, humanShareLabel } from "../lib/files";
import { AccessDeniedPanel } from "./AccessDeniedPanel";
import { ClientRequestsSection } from "./ClientRequestsSection";
import { FileTable } from "./FileTable";
import { HostOfflinePanel } from "./HostOfflinePanel";
import { TaildriveUnreachablePanel } from "./TaildriveUnreachablePanel";

export interface UploadProgress {
  current: number;
  total: number;
  name: string;
}

interface ClientFilesScreenProps {
  host: HostInfo;
  share: string;
  path: string[];
  entries: FileEntry[];
  loading: boolean;
  error: CommandError | null;
  upload: UploadProgress | null;
  downloadingName: string | null;
  actionError: string | null;
  uploadErrors: string[];
  requests: LinkRequestItem[];
  requestsLoading: boolean;
  requestsError: string | null;
  nowSeconds: number;
  sharedFiles: string[];
  onUploadSharedFiles: () => void;
  onDismissSharedFiles: () => void;
  onRetry: () => void;
  onUpload: () => void;
  onNewFolder: () => void;
  onDownload: (entry: FileEntry) => void;
  onShare: (entry: FileEntry) => void;
  onRename: (entry: FileEntry) => void;
  onDelete: (entry: FileEntry) => void;
  onOpenFolder: (entry: FileEntry) => void;
  onNavigatePath: (path: string[]) => void;
  onBackToHost: () => void;
  onCopySnippet: () => void;
  onOpenAdmin: () => void;
  onRefreshRequests: () => void;
  onCopyLink: (url: string) => Promise<void> | void;
}

export function ClientFilesScreen({
  host,
  share,
  path,
  entries,
  loading,
  error,
  upload,
  downloadingName,
  actionError,
  uploadErrors,
  requests,
  requestsLoading,
  requestsError,
  nowSeconds,
  sharedFiles,
  onUploadSharedFiles,
  onDismissSharedFiles,
  onRetry,
  onUpload,
  onNewFolder,
  onDownload,
  onShare,
  onRename,
  onDelete,
  onOpenFolder,
  onNavigatePath,
  onBackToHost,
  onCopySnippet,
  onOpenAdmin,
  onRefreshRequests,
  onCopyLink,
}: ClientFilesScreenProps) {
  if (!host.online) {
    return (
      <HostOfflinePanel
        hostName={host.displayName}
        lastSeen={formatLastSeen(host.lastSeen)}
        scope="folder"
        onRetry={onRetry}
      />
    );
  }

  if (error?.code === "access_denied") {
    return (
      <AccessDeniedPanel
        onRetry={onRetry}
        onBackToDevices={onBackToHost}
        onCopySnippet={onCopySnippet}
        onOpenAdmin={onOpenAdmin}
      />
    );
  }

  if (error?.code === "not_found") {
    return (
      <>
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
          <button
            type="button"
            className="btn btn-outline btn-sm"
            onClick={onBackToHost}
          >
            ← Back to {host.displayName}
          </button>
        </div>
        <div className="empty">
          <div className="empty-title">This Shared Folder is unavailable</div>
          <div className="empty-body">
            The Host no longer exposes this Taildrive share. TailCloud does not
            delete anything automatically.
          </div>
        </div>
      </>
    );
  }

  if (error) {
    return <TaildriveUnreachablePanel onRetry={onRetry} />;
  }

  const busy = loading || upload !== null || downloadingName !== null;
  const shareLabel = humanShareLabel(share);
  const folderRequests = requests.filter(
    (request) => request.sharedFolderId === share,
  );

  return (
    <>
      <nav className="path-bar" aria-label="Folder path">
        <button
          type="button"
          className="btn btn-ghost btn-sm"
          onClick={() => onNavigatePath(path.slice(0, -1))}
          disabled={path.length === 0 || busy}
        >
          ↑ Up
        </button>
        <span className="crumbs">
          <button
            type="button"
            className="crumb"
            onClick={() => onNavigatePath([])}
            disabled={path.length === 0 || busy}
          >
            {shareLabel}
          </button>
          {path.map((segment, index) => (
            <span key={`${segment}-${index}`} className="crumb-wrap">
              <span className="sep" aria-hidden="true">
                /
              </span>
              {index === path.length - 1 ? (
                <span className="crumb current">{segment}</span>
              ) : (
                <button
                  type="button"
                  className="crumb"
                  onClick={() => onNavigatePath(path.slice(0, index + 1))}
                  disabled={busy}
                >
                  {segment}
                </button>
              )}
            </span>
          ))}
        </span>
      </nav>
      <p className="note-line" style={{ marginBottom: 14 }}>
        Select one or more files to upload to this folder.
      </p>
      {upload ? (
        <div className="status-line" role="status" style={{ marginTop: 0 }}>
          <span className="dot warn" />
          Uploading {upload.name} ({upload.current} of {upload.total})…
        </div>
      ) : null}
      {downloadingName ? (
        <div className="status-line" role="status" style={{ marginTop: 0 }}>
          <span className="dot warn" />
          Downloading {downloadingName}…
        </div>
      ) : null}
      {loading ? (
        <div className="status-line" role="status" style={{ marginTop: 0 }}>
          <span className="dot warn" />
          Loading folder…
        </div>
      ) : null}
      {actionError ? (
        <div className="error-line mb-4" role="alert">
          {actionError}
        </div>
      ) : null}
      {uploadErrors.length > 0 ? (
        <div className="error-line mb-4" role="alert">
          {uploadErrors.map((message) => (
            <div key={message}>{message}</div>
          ))}
        </div>
      ) : null}
      {sharedFiles.length > 0 ? (
        <div className="callout client-shared-banner">
          <span>
            <strong>
              {sharedFiles.length} file{sharedFiles.length === 1 ? "" : "s"}{" "}
              shared to TailCloud.
            </strong>{" "}
            Upload them to this Shared Folder.
          </span>
          <span className="inline-actions">
            <button
              type="button"
              className="btn btn-primary btn-sm"
              onClick={onUploadSharedFiles}
              disabled={busy}
            >
              Upload shared files
            </button>
            <button
              type="button"
              className="btn btn-ghost btn-sm"
              onClick={onDismissSharedFiles}
            >
              Dismiss
            </button>
          </span>
        </div>
      ) : null}

      {!loading && entries.length === 0 ? (
        <div className="empty">
          <div className="empty-title">This folder is empty</div>
          <div className="empty-body">Upload files or create a folder.</div>
          <div className="empty-actions">
            <button
              type="button"
              className="btn btn-primary"
              onClick={onUpload}
              disabled={busy}
            >
              Upload
            </button>
            <button
              type="button"
              className="btn btn-outline"
              onClick={onNewFolder}
              disabled={busy}
            >
              New folder
            </button>
          </div>
        </div>
      ) : null}

      {entries.length > 0 ? (
        <FileTable
          entries={entries}
          disabled={busy}
          onOpenFolder={onOpenFolder}
          renderInlineActions={(entry) => (
            <button
              type="button"
              className="btn btn-primary btn-sm"
              onClick={() => onShare(entry)}
              disabled={busy}
            >
              Share
            </button>
          )}
          renderActions={(entry, closeMenu) => (
            <>
              <button
                type="button"
                role="menuitem"
                className="menu-item"
                disabled={busy || entry.isDir}
                onClick={() => {
                  closeMenu();
                  onDownload(entry);
                }}
              >
                Download / Open
              </button>
              {entry.isDir ? null : (
                <p className="menu-note">
                  Opens with your system&apos;s default app. No in-app preview
                  or editing.
                </p>
              )}
              <button
                type="button"
                role="menuitem"
                className="menu-item"
                disabled={busy}
                onClick={() => {
                  closeMenu();
                  onRename(entry);
                }}
              >
                Rename
              </button>
              <button
                type="button"
                role="menuitem"
                className="menu-item danger"
                disabled={busy}
                onClick={() => {
                  closeMenu();
                  onDelete(entry);
                }}
              >
                Delete
              </button>
            </>
          )}
        />
      ) : null}
      <ClientRequestsSection
        requests={folderRequests}
        loading={requestsLoading}
        error={requestsError}
        nowSeconds={nowSeconds}
        onRefresh={onRefreshRequests}
        onCopy={onCopyLink}
      />
    </>
  );
}
