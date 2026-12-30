import type { UpdateStatus } from "../lib/bridge";
import { Dialog } from "./Dialog";

interface UpdateRestartDialogProps {
  status: UpdateStatus;
  pending: boolean;
  error: string | null;
  onRestart: () => void;
  onLater: () => void;
}

export function UpdateRestartDialog({
  status,
  pending,
  error,
  onRestart,
  onLater,
}: UpdateRestartDialogProps) {
  const titleId = "update-restart-title";
  return (
    <Dialog titleId={titleId} onEscape={pending ? undefined : onLater}>
      <h2 id={titleId} className="dialog-title">
        Restart to update TailCloud
      </h2>
      <p className="dialog-body">
        TailCloud {status.version} has been downloaded and verified. Restart to
        finish updating.
      </p>
      {status.notes ? (
        <p className="dialog-body" style={{ marginTop: 8 }}>
          {status.notes}
        </p>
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
          onClick={onLater}
          disabled={pending}
        >
          Later
        </button>
        <button
          type="button"
          className="btn btn-primary"
          onClick={onRestart}
          disabled={pending}
        >
          {pending ? "Restarting…" : "Restart now"}
        </button>
      </div>
    </Dialog>
  );
}
