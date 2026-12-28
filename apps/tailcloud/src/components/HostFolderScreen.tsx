import type { FileEntry, SharedFolder } from "../lib/bridge";
import { FileTable } from "./FileTable";

interface HostFolderScreenProps {
  folder: SharedFolder;
  tab: "contents" | "links";
  entries: FileEntry[];
  loading: boolean;
  error: string | null;
  onTabChange: (tab: "contents" | "links") => void;
  onRetry: () => void;
}

export function HostFolderScreen({
  folder,
  tab,
  entries,
  loading,
  error,
  onTabChange,
  onRetry,
}: HostFolderScreenProps) {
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
          Links <span className="badge slice">Slice 03</span>
        </button>
      </div>

      {tab === "links" ? (
        <div className="placeholder">
          <span className="badge slice">Placeholder · Slice 03</span>
          <h3>Share Links for this Shared Folder</h3>
          <p>
            Download Links, Drop Links, Client Link Requests and the activity
            log are added in Slice 03.
          </p>
          <p className="note-line">
            Client link requests are off by default for every new Shared
            Folder.
          </p>
        </div>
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
          {entries.length > 0 ? <FileTable entries={entries} /> : null}
        </>
      )}
    </>
  );
}
