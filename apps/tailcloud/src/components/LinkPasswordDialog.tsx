import { useState } from "react";
import type { ShareLink } from "../lib/bridge";
import { Dialog } from "./Dialog";

interface LinkPasswordDialogProps {
  link: ShareLink;
  pending: boolean;
  error: string | null;
  onCancel: () => void;
  onSubmit: (password: string) => void;
  onRemove: () => void;
}

export function LinkPasswordDialog({
  link,
  pending,
  error,
  onCancel,
  onSubmit,
  onRemove,
}: LinkPasswordDialogProps) {
  const titleId = "link-password-title";
  const [password, setPassword] = useState("");
  const protectedLink = link.passwordSet;

  return (
    <Dialog titleId={titleId} onEscape={pending ? undefined : onCancel}>
      <h2 id={titleId} className="dialog-title">
        {protectedLink ? "Change password" : "Set password"}
      </h2>
      <p className="dialog-body">
        {protectedLink
          ? "This Share Link is password protected. Enter a new password or remove protection."
          : "Recipients must enter this password before viewing or downloading this Share Link."}
      </p>
      <div className="field">
        <label className="field-label" htmlFor="link-password-input">
          {protectedLink ? "New password" : "Password"}
        </label>
        <input
          id="link-password-input"
          className="text-input"
          type="password"
          value={password}
          onChange={(event) => setPassword(event.target.value)}
          disabled={pending}
          autoFocus
          autoComplete="new-password"
        />
      </div>
      {pending ? (
        <div className="status-line" role="status">
          <span className="dot warn" />
          Updating password…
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
        {protectedLink ? (
          <button
            type="button"
            className="btn btn-danger"
            onClick={onRemove}
            disabled={pending}
          >
            Remove password
          </button>
        ) : null}
        <button
          type="button"
          className="btn btn-primary"
          onClick={() => onSubmit(password)}
          disabled={pending || password.length === 0}
        >
          {protectedLink ? "Save password" : "Set password"}
        </button>
      </div>
    </Dialog>
  );
}
