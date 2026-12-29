import { useState, type ReactNode } from "react";
import type { FileEntry } from "../lib/bridge";
import { formatFileSize } from "../lib/files";
import { FileIcon, FolderIcon } from "./icons";

interface FileTableProps {
  entries: FileEntry[];
  disabled?: boolean;
  onOpenFolder?: (entry: FileEntry) => void;
  renderActions?: (entry: FileEntry, closeMenu: () => void) => ReactNode;
  renderInlineActions?: (entry: FileEntry) => ReactNode;
}

export function FileTable({
  entries,
  disabled = false,
  onOpenFolder,
  renderActions,
  renderInlineActions,
}: FileTableProps) {
  const [openMenu, setOpenMenu] = useState<string | null>(null);

  return (
    <table className="file-table">
      <thead>
        <tr>
          <th>Name</th>
          <th className="num">Size</th>
          <th className="num">Modified</th>
          <th />
        </tr>
      </thead>
      <tbody>
        {entries.map((entry) => (
          <tr key={entry.name}>
            <td>
              <span className="tname">
                {entry.isDir ? <FolderIcon /> : <FileIcon />}
                {entry.isDir && onOpenFolder ? (
                  <button
                    type="button"
                    className="link-button"
                    onClick={() => onOpenFolder(entry)}
                    disabled={disabled}
                  >
                    {entry.name}
                  </button>
                ) : (
                  entry.name
                )}
              </span>
            </td>
            <td className="num">
              {entry.isDir ? "—" : formatFileSize(entry.size)}
            </td>
            <td className="num">{entry.modified ?? "—"}</td>
            <td className="num">
              {renderInlineActions || renderActions ? (
                <span className="inline-actions">
                  {renderInlineActions ? renderInlineActions(entry) : null}
                  {renderActions ? (
                    <div className="row-menu">
                      <button
                        type="button"
                        className="btn btn-ghost btn-sm"
                        aria-label={`Actions for ${entry.name}`}
                        aria-haspopup="menu"
                        aria-expanded={openMenu === entry.name}
                        onClick={() =>
                          setOpenMenu((current) =>
                            current === entry.name ? null : entry.name,
                          )
                        }
                        disabled={disabled}
                      >
                        ⋯
                      </button>
                      {openMenu === entry.name ? (
                        <div className="row-menu-panel" role="menu">
                          {renderActions(entry, () => setOpenMenu(null))}
                        </div>
                      ) : null}
                    </div>
                  ) : null}
                </span>
              ) : null}
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
