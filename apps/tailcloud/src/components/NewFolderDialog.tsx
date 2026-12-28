import { useState } from "react";
import { validateEntryName } from "../lib/files";
import { Dialog } from "./Dialog";

interface NewFolderDialogProps {
  folder: string;
  host: string;
  pending: boolean;
  error: string | null;
  onCancel: () => void;
  onConfirm: (name: string) => void;
}

export function NewFolderDialog({
  folder,
  host,
  pending,
  error,
  onCancel,
  onConfirm,
}: NewFolderDialogProps) {
  const titleId = "new-folder-title";
  const [name, setName] = useState("");
  const validation = name.length > 0 ? validateEntryName(name) : null;
  const trimmed = name.trim();
  const canCreate = trimmed.length > 0 && !validation && !pending;

  return (
    <Dialog titleId={titleId} onEscape={pending ? undefined : onCancel}>
      <h2 id={titleId} className="dialog-title">
        New folder
      </h2>
      <p className="dialog-body">
        Create a folder inside {folder} on {host}.
      </p>
      <div className="field">
        <label className="field-label" htmlFor="new-folder-name">
          Folder name
        </label>
        <input
          id="new-folder-name"
          className="text-input"
          type="text"
          value={name}
          onChange={(event) => setName(event.target.value)}
          disabled={pending}
          autoFocus
          autoComplete="off"
          spellCheck={false}
        />
        {validation ? (
          <div className="error-line" role="alert">
            {validation}
          </div>
        ) : null}
      </div>
      {pending ? (
        <div className="status-line" role="status">
          <span className="dot warn" />
          Creating folder…
        </div>
      ) : null}
      {error ? (
        <div className="error-line" role="alert">
          {error}
        </div>
      ) : null}
      <div className="d-actions">
        <button
          type="button"
          className="btn btn-outline"
          onClick={onCancel}
          disabled={pending}
        >
          Cancel
        </button>
        <button
          type="button"
          className="btn btn-primary"
          onClick={() => onConfirm(trimmed)}
          disabled={!canCreate}
        >
          Create
        </button>
      </div>
    </Dialog>
  );
}
