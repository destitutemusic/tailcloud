import type { SharedFolder } from "../lib/bridge";
import { Dialog } from "./Dialog";

interface RemoveFolderDialogProps {
  folder: SharedFolder;
  pending: boolean;
  error: string | null;
  onCancel: () => void;
  onConfirm: () => void;
}

export function RemoveFolderDialog({
  folder,
  pending,
  error,
  onCancel,
  onConfirm,
}: RemoveFolderDialogProps) {
  const titleId = "remove-folder-title";
  return (
    <Dialog
      titleId={titleId}
      danger
      onEscape={pending ? undefined : onCancel}
    >
      <h2 id={titleId} className="dialog-title">
        Remove {folder.name}?
      </h2>
      <p className="dialog-body">
        This stops sharing the folder with your Tailnet and removes its
        Taildrive share. Files on this computer are not deleted. Active Share
        Links for this folder stop working.
      </p>
      {pending ? (
        <div className="status-line" role="status">
          <span className="dot warn" />
          Removing Taildrive share…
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
          autoFocus
        >
          Cancel
        </button>
        <button
          type="button"
          className="btn btn-danger"
          onClick={onConfirm}
          disabled={pending}
        >
          Remove folder
        </button>
      </div>
    </Dialog>
  );
}
