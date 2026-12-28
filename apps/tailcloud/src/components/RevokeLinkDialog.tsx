import type { ShareLink } from "../lib/bridge";
import { Dialog } from "./Dialog";

interface RevokeLinkDialogProps {
  link: ShareLink;
  pending: boolean;
  error: string | null;
  onCancel: () => void;
  onConfirm: () => void;
}

export function RevokeLinkDialog({
  link,
  pending,
  error,
  onCancel,
  onConfirm,
}: RevokeLinkDialogProps) {
  const titleId = "revoke-link-title";
  return (
    <Dialog titleId={titleId} danger onEscape={pending ? undefined : onCancel}>
      <h2 id={titleId} className="dialog-title">
        Revoke this Share Link?
      </h2>
      <p className="dialog-body">
        This link stops working immediately and cannot be restored. Anyone
        opening it will see &quot;This link is no longer available.&quot;
      </p>
      <p className="note-line" style={{ marginTop: 8 }}>
        {link.label?.trim() || link.target}
      </p>
      {pending ? (
        <div className="status-line" role="status">
          <span className="dot warn" />
          Revoking Share Link…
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
          Revoke link
        </button>
      </div>
    </Dialog>
  );
}
