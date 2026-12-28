import { useState } from "react";
import { validateEntryName } from "../lib/files";
import { Dialog } from "./Dialog";

interface RenameDialogProps {
  entryName: string;
  isDir: boolean;
  folder: string;
  pending: boolean;
  error: string | null;
  onCancel: () => void;
  onConfirm: (newName: string) => void;
}

export function RenameDialog({
  entryName,
  isDir,
  folder,
  pending,
  error,
  onCancel,
  onConfirm,
}: RenameDialogProps) {
  const titleId = "rename-entry-title";
  const [name, setName] = useState(entryName);
  const validation = validateEntryName(name);
  const trimmed = name.trim();
  const canSave =
    !validation && trimmed.length > 0 && trimmed !== entryName && !pending;

  return (
    <Dialog titleId={titleId} onEscape={pending ? undefined : onCancel}>
      <h2 id={titleId} className="dialog-title">
        Rename {entryName}
      </h2>
      <p className="dialog-body">
        The {isDir ? "folder" : "file"} keeps its contents and stays in{" "}
        {folder}.
      </p>
      <div className="field">
        <label className="field-label" htmlFor="rename-entry-name">
          New name
        </label>
        <input
          id="rename-entry-name"
          className="text-input"
          type="text"
          value={name}
          onChange={(event) => setName(event.target.value)}
          disabled={pending}
          autoFocus
          autoComplete="off"
          spellCheck={false}
        />
        {name.length > 0 && validation ? (
          <div className="error-line" role="alert">
            {validation}
          </div>
        ) : null}
      </div>
      {pending ? (
        <div className="status-line" role="status">
          <span className="dot warn" />
          Renaming…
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
          disabled={!canSave}
        >
          Save
        </button>
      </div>
    </Dialog>
  );
}
