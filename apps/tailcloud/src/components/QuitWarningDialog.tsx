import type { QuitWarning } from "../lib/bridge";
import { Dialog } from "./Dialog";

interface QuitWarningDialogProps {
  warning: QuitWarning;
  onKeepRunning: () => void;
  onQuitAnyway: () => void;
}

export function QuitWarningDialog({
  warning,
  onKeepRunning,
  onQuitAnyway,
}: QuitWarningDialogProps) {
  const titleId = "quit-warning-title";
  return (
    <Dialog titleId={titleId} danger onEscape={onKeepRunning}>
      <h2 id={titleId} className="dialog-title">
        {warning.title}
      </h2>
      <p className="dialog-body">{warning.body}</p>
      <div className="d-actions">
        <button
          type="button"
          className="btn btn-primary"
          onClick={onKeepRunning}
          autoFocus
        >
          Keep running in tray
        </button>
        <button
          type="button"
          className="btn btn-danger"
          onClick={onQuitAnyway}
        >
          Quit anyway
        </button>
      </div>
    </Dialog>
  );
}
