import { Dialog } from "./Dialog";

interface DeleteEntryDialogProps {
  entryName: string;
  pending: boolean;
  error: string | null;
  onCancel: () => void;
  onConfirm: () => void;
}

export function DeleteEntryDialog({
  entryName,
  pending,
  error,
  onCancel,
  onConfirm,
}: DeleteEntryDialogProps) {
  const titleId = "delete-entry-title";
  return (
    <Dialog titleId={titleId} danger onEscape={pending ? undefined : onCancel}>
      <h2 id={titleId} className="dialog-title">
        Delete {entryName}?
      </h2>
      <p className="dialog-body">
        This permanently deletes the item from the Shared Folder. There is no
        trash or undo.
      </p>
      {pending ? (
        <div className="status-line" role="status">
          <span className="dot warn" />
          Deleting…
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
          Delete
        </button>
      </div>
    </Dialog>
  );
}
