import { useState } from "react";
import {
  api,
  isCommandError,
  type LinkPasswordAction,
  type ShareLink,
} from "../lib/bridge";
import { Dialog } from "./Dialog";

interface EditLinkDialogProps {
  link: ShareLink;
  onCancel: () => void;
  onUpdated: (link: ShareLink) => void;
}

const EXPIRY_OPTIONS: Array<{ label: string; value: number | null }> = [
  { label: "1 day", value: 1 },
  { label: "7 days", value: 7 },
  { label: "30 days", value: 30 },
  { label: "Never", value: null },
];

type PasswordMode = "keep" | "set" | "remove";

function initialExpiry(link: ShareLink): number | null {
  if (
    link.expiryDays === null ||
    link.expiryDays === 1 ||
    link.expiryDays === 7 ||
    link.expiryDays === 30
  ) {
    return link.expiryDays;
  }
  return 7;
}

export function EditLinkDialog({
  link,
  onCancel,
  onUpdated,
}: EditLinkDialogProps) {
  const titleId = "edit-link-title";
  const [label, setLabel] = useState(link.label ?? "");
  const [expiryDays, setExpiryDays] = useState<number | null>(
    initialExpiry(link),
  );
  const [expiryTouched, setExpiryTouched] = useState(false);
  const [passwordMode, setPasswordMode] = useState<PasswordMode>(
    link.passwordSet ? "keep" : "set",
  );
  const [password, setPassword] = useState("");
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const saveDisabled =
    pending ||
    (link.passwordSet && passwordMode === "set" && password.length === 0);

  const handleSave = async () => {
    if (saveDisabled) return;
    setPending(true);
    setError(null);
    let passwordAction: LinkPasswordAction = "keep";
    let passwordValue: string | null = null;
    if (link.passwordSet) {
      if (passwordMode === "remove") {
        passwordAction = "remove";
      } else if (passwordMode === "set") {
        passwordAction = "set";
        passwordValue = password;
      }
    } else if (password.length > 0) {
      passwordAction = "set";
      passwordValue = password;
    }
    try {
      const updated = await api.editShareLink(
        link.id,
        label.trim() ? label.trim() : null,
        expiryDays,
        expiryTouched,
        passwordAction,
        passwordValue,
      );
      onUpdated(updated);
    } catch (err) {
      setError(
        isCommandError(err) && err.code === "invalid_password"
          ? err.message
          : "Couldn't update the Share Link. Try again.",
      );
    } finally {
      setPending(false);
    }
  };

  return (
    <Dialog titleId={titleId} onEscape={pending ? undefined : onCancel}>
      <h2 id={titleId} className="dialog-title">
        Edit Share Link
      </h2>
      <p className="dialog-body">
        {link.label?.trim() || link.target} · changes apply on the next request.
      </p>
      <div className="field">
        <label className="field-label" htmlFor="edit-link-label">
          Label (optional)
        </label>
        <input
          id="edit-link-label"
          className="text-input"
          value={label}
          onChange={(event) => setLabel(event.target.value)}
          disabled={pending}
          autoFocus
        />
      </div>
      <fieldset className="field" style={{ border: 0, padding: 0, margin: 0 }}>
        <legend className="field-label">Expires</legend>
        <div className="radio-row">
          {EXPIRY_OPTIONS.map((option) => (
            <label
              key={option.label}
              className={`radio ${expiryDays === option.value ? "sel" : ""}`}
            >
              <input
                type="radio"
                name="edit-link-expiry"
                checked={expiryDays === option.value}
                onChange={() => {
                  setExpiryDays(option.value);
                  setExpiryTouched(true);
                }}
                disabled={pending}
              />
              {option.label}
            </label>
          ))}
        </div>
      </fieldset>
      <fieldset className="field" style={{ border: 0, padding: 0, margin: 0 }}>
        <legend className="field-label">Password</legend>
        {link.passwordSet ? (
          <>
            <div className="radio-row">
              {(
                [
                  ["keep", "Keep current password"],
                  ["set", "Set new password"],
                  ["remove", "Remove password"],
                ] as Array<[PasswordMode, string]>
              ).map(([mode, optionLabel]) => (
                <label
                  key={mode}
                  className={`radio ${passwordMode === mode ? "sel" : ""}`}
                >
                  <input
                    type="radio"
                    name="edit-link-password-mode"
                    checked={passwordMode === mode}
                    onChange={() => setPasswordMode(mode)}
                    disabled={pending}
                  />
                  {optionLabel}
                </label>
              ))}
            </div>
            {passwordMode === "set" ? (
              <div className="field" style={{ marginTop: 10 }}>
                <label className="field-label" htmlFor="edit-link-password">
                  New password
                </label>
                <input
                  id="edit-link-password"
                  className="text-input"
                  type="password"
                  value={password}
                  onChange={(event) => setPassword(event.target.value)}
                  disabled={pending}
                  autoComplete="new-password"
                />
              </div>
            ) : null}
          </>
        ) : (
          <div className="field" style={{ marginTop: 0 }}>
            <label className="field-label" htmlFor="edit-link-password">
              Password (optional)
            </label>
            <input
              id="edit-link-password"
              className="text-input"
              type="password"
              value={password}
              onChange={(event) => setPassword(event.target.value)}
              disabled={pending}
              autoComplete="new-password"
            />
          </div>
        )}
      </fieldset>
      {pending ? (
        <div className="status-line" role="status">
          <span className="dot warn" />
          Saving changes…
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
          onClick={() => void handleSave()}
          disabled={saveDisabled}
        >
          Save changes
        </button>
      </div>
    </Dialog>
  );
}
