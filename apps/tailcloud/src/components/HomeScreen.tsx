import type { HostInfo, SharedFolder } from "../lib/bridge";
import { HostsList } from "./HostsList";

interface HomeScreenProps {
  folders: SharedFolder[];
  hosts: HostInfo[];
  onAttach: () => void;
  onRemove: (folder: SharedFolder) => void;
  onOpenFolder: (folder: SharedFolder, tab: "contents" | "links") => void;
  onOpenHost: (host: HostInfo) => void;
  attachingFolderName: string | null;
  attachError: string | null;
  attachBusy: boolean;
}

export function HomeScreen({
  folders,
  hosts,
  onAttach,
  onRemove,
  onOpenFolder,
  onOpenHost,
  attachingFolderName,
  attachError,
  attachBusy,
}: HomeScreenProps) {
  return (
    <>
      {attachingFolderName ? (
        <div className="status-line" role="status">
          <span className="dot warn" />
          Creating the Taildrive share for {attachingFolderName}…
        </div>
      ) : null}
      {attachError ? (
        <div className="error-line mb-4" role="alert">
          {attachError}
        </div>
      ) : null}
      <section className="section-block" aria-labelledby="shared-folders-heading">
        <div className="sect-head">
          <h2 id="shared-folders-heading">Shared folders</h2>
          <span className="meta">
            {folders.length === 0 ? "0" : `${folders.length} SHARED`}
          </span>
        </div>
        {folders.length === 0 ? (
          <div className="empty">
            <div className="empty-title">No Shared Folders yet</div>
            <div className="empty-body">
              Attach a folder to make it available to your Devices on this
              Tailnet.
            </div>
            <button
              type="button"
              className="btn btn-primary"
              onClick={onAttach}
              disabled={attachBusy}
            >
              Attach a folder
            </button>
          </div>
        ) : (
          <div className="space-y">
            {folders.map((folder) => (
              <article
                key={folder.sharedFolderId}
                className="card shared"
                aria-label={folder.name}
              >
                <div className="card-head">
                  <div className="min-w-0 flex-1">
                    <div className="card-title">{folder.name}</div>
                    <div className="card-path">{folder.path}</div>
                    <div className="card-path">
                      Taildrive: {folder.sharedFolderId}
                    </div>
                  </div>
                  {folder.available === false ? (
                    <span className="badge bad">Unavailable</span>
                  ) : (
                    <span className="badge ok">Shared</span>
                  )}
                </div>
                {folder.available === false ? (
                  <p className="note-line" style={{ marginTop: 10 }}>
                    This folder&apos;s Taildrive share is missing on the Host.
                    It is not removed automatically.
                  </p>
                ) : null}
                <div className="card-links">
                  <div className="sect-head">
                    <h2>Links</h2>
                    <span className="meta">No Share Links yet</span>
                  </div>
                  <p className="note-line">
                    Client link requests are off by default for this Shared
                    Folder.
                  </p>
                </div>
                <div className="card-actions">
                  <button
                    type="button"
                    className="btn btn-outline btn-sm"
                    onClick={() => onOpenFolder(folder, "contents")}
                  >
                    Open
                  </button>
                  <button
                    type="button"
                    className="btn btn-outline btn-sm"
                    onClick={() => onOpenFolder(folder, "links")}
                  >
                    Links
                  </button>
                  <button
                    type="button"
                    className="btn btn-ghost btn-sm"
                    onClick={() => onRemove(folder)}
                  >
                    Remove
                  </button>
                </div>
              </article>
            ))}
          </div>
        )}
      </section>
      <section className="section-block" aria-labelledby="other-hosts-heading">
        <div className="sect-head">
          <h2 id="other-hosts-heading">Other hosts</h2>
          <span className="meta">DISCOVERED</span>
        </div>
        {hosts.length === 0 ? (
          <div className="empty">
            <div className="empty-title">No other TailCloud Devices found</div>
            <div className="empty-body">
              TailCloud finds Hosts automatically on your Tailnet. If none
              appear, check Tailscale ACLs or a firewall blocking port 47800.
            </div>
          </div>
        ) : (
          <HostsList hosts={hosts} onOpen={onOpenHost} />
        )}
      </section>
    </>
  );
}
