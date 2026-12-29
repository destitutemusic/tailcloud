import { useEffect, useRef, useState } from "react";
import {
  api,
  isCommandError,
  type FileEntry,
  type HostInfo,
  type LinkRequestItem,
  type LinkRequestPolicy,
} from "../lib/bridge";
import { humanShareLabel } from "../lib/files";
import { Dialog } from "./Dialog";

interface RequestLinkDialogProps {
  host: HostInfo;
  share: string;
  path: string[];
  entry: FileEntry;
  onClose: () => void;
  onGranted: () => void;
}

interface LoadError {
  code: string;
  message: string;
}

const EXPIRY_OPTIONS: Array<{ label: string; value: number | null }> = [
  { label: "1 day", value: 1 },
  { label: "7 days", value: 7 },
  { label: "30 days", value: 30 },
  { label: "Never", value: null },
];

function toLoadError(error: unknown): LoadError {
  if (isCommandError(error)) {
    return { code: error.code, message: error.message };
  }
  return { code: "unknown", message: "Couldn't check Link Request settings." };
}

function submitErrorCopy(error: unknown): string {
  if (isCommandError(error)) {
    switch (error.code) {
      case "host_offline":
        return "The Host is offline. Link Requests need TailCloud and Tailscale running on the Host.";
      case "forbidden":
        return "Only members of this Tailnet can request links from this Host.";
      case "not_found":
        return "This Shared Folder is unavailable for Link Requests.";
      default:
        return error.message || "Couldn't send the Link Request. Try again.";
    }
  }
  return "Couldn't send the Link Request. Try again.";
}

export function RequestLinkDialog({
  host,
  share,
  path,
  entry,
  onClose,
  onGranted,
}: RequestLinkDialogProps) {
  const titleId = "request-link-title";
  const segments = [...path, entry.name];
  const targetInvalid = segments.some(
    (segment) =>
      segment.length === 0 ||
      segment === "." ||
      segment === ".." ||
      segment.includes("/") ||
      segment.includes("\\") ||
      segment.includes("\0"),
  );
  const target = segments.join("/");
  const displayTarget = `${entry.name}${entry.isDir ? "/" : ""}`;

  const [policy, setPolicy] = useState<LinkRequestPolicy | null>(null);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<LoadError | null>(null);
  const [kindChoice, setKindChoice] = useState<"download" | "drop" | null>(
    null,
  );
  const [expiryChoice, setExpiryChoice] = useState<
    number | null | undefined
  >(undefined);
  const [password, setPassword] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [submitError, setSubmitError] = useState<string | null>(null);
  const [denial, setDenial] = useState<string | null>(null);
  const [granted, setGranted] = useState<LinkRequestItem | null>(null);
  const [copied, setCopied] = useState(false);
  const [copiedMessage, setCopiedMessage] = useState("");
  const copyTimerRef = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
      }
    };
  }, []);

  useEffect(() => {
    let cancelled = false;
    api
      .clientGetLinkRequestPolicy(host.magicDnsName, share)
      .then((next) => {
        if (cancelled) return;
        setPolicy(next);
        setLoadError(null);
      })
      .catch((error: unknown) => {
        if (cancelled) return;
        setLoadError(toLoadError(error));
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [host.magicDnsName, share]);

  const retryLoad = () => {
    setLoading(true);
    setLoadError(null);
    api
      .clientGetLinkRequestPolicy(host.magicDnsName, share)
      .then((next) => {
        setPolicy(next);
        setLoadError(null);
      })
      .catch((error: unknown) => setLoadError(toLoadError(error)))
      .finally(() => setLoading(false));
  };

  const handleCopy = async (url: string) => {
    if (!url) return;
    try {
      await api.copyText(url);
    } catch {
      return;
    }
    setCopied(true);
    setCopiedMessage("Copied to clipboard");
    if (copyTimerRef.current !== null) {
      window.clearTimeout(copyTimerRef.current);
    }
    copyTimerRef.current = window.setTimeout(() => {
      setCopied(false);
      setCopiedMessage("");
    }, 1200);
  };

  if (loading && !policy) {
    return (
      <Dialog titleId={titleId} onEscape={onClose}>
        <h2 id={titleId} className="dialog-title">
          Request a link
        </h2>
        <p className="dialog-body">
          Target: {displayTarget} · {humanShareLabel(share)}
        </p>
        <div className="status-line" role="status">
          <span className="dot warn" />
          Checking Link Request settings…
        </div>
        <div className="d-actions">
          <button type="button" className="btn btn-outline" onClick={onClose}>
            Close
          </button>
        </div>
      </Dialog>
    );
  }

  if (loadError || !policy) {
    const code = loadError?.code ?? "unknown";
    let message = "Couldn't check Link Request settings for this Shared Folder.";
    let canRetry = true;
    if (code === "forbidden") {
      message =
        "Only members of this Tailnet can request links from this Host.";
      canRetry = false;
    } else if (code === "not_found") {
      message = "This Shared Folder is unavailable for Link Requests.";
      canRetry = false;
    } else if (code === "host_offline") {
      message =
        "The Host is offline. Link Requests need TailCloud and Tailscale running on the Host.";
    }
    return (
      <Dialog titleId={titleId} onEscape={onClose}>
        <h2 id={titleId} className="dialog-title">
          Request a link
        </h2>
        <p className="dialog-body">
          Target: {displayTarget} · {humanShareLabel(share)}
        </p>
        <p className="dialog-body" role="alert" style={{ marginTop: 12 }}>
          {message}
        </p>
        <div className="d-actions">
          <button type="button" className="btn btn-outline" onClick={onClose}>
            Close
          </button>
          {canRetry ? (
            <button
              type="button"
              className="btn btn-primary"
              onClick={retryLoad}
            >
              Retry
            </button>
          ) : null}
        </div>
      </Dialog>
    );
  }

  if (!policy.requestsEnabled) {
    return (
      <Dialog titleId={titleId} onEscape={onClose}>
        <h2 id={titleId} className="dialog-title">
          Request a link
        </h2>
        <p className="dialog-body">
          Target: {displayTarget} · {humanShareLabel(share)}
        </p>
        <p className="dialog-body" style={{ marginTop: 12 }}>
          Link Requests are off for this Shared Folder. The Host Owner controls
          whether Clients can request Share Links here.
        </p>
        <div className="d-actions">
          <button type="button" className="btn btn-outline" onClick={onClose}>
            Close
          </button>
        </div>
      </Dialog>
    );
  }

  if (granted) {
    const url = granted.shareLink.url;
    return (
      <Dialog titleId={titleId} onEscape={onClose}>
        <h2 id={titleId} className="dialog-title">
          Share Link created
        </h2>
        <p className="dialog-body">
          Target: {displayTarget} · {humanShareLabel(share)}
        </p>
        {url ? (
          <div className="field">
            <label className="field-label" htmlFor="request-link-url">
              Link
            </label>
            <input
              id="request-link-url"
              className="text-input mono"
              type="text"
              readOnly
              value={url}
            />
          </div>
        ) : (
          <div className="callout">
            <span>
              <strong>The Host hasn&apos;t made this link ready to copy yet.</strong>{" "}
              It will be usable once the Host has Funnel ready; refresh My
              requests later.
            </span>
          </div>
        )}
        <div className="created-actions">
          {url ? (
            <button
              type="button"
              className="btn btn-primary"
              onClick={() => void handleCopy(url)}
            >
              {copied ? "Copied" : "Copy link"}
            </button>
          ) : null}
          <button type="button" className="btn btn-ghost" onClick={onClose}>
            Done
          </button>
        </div>
        <div className="copied" role="status">
          {copiedMessage}
        </div>
        <div className="callout">
          <span>
            <strong>This link only works while this Host is online.</strong>{" "}
            The Host Owner can revoke it at any time.
          </span>
        </div>
        {granted.kind === "drop" ? (
          <p className="note-line" style={{ marginTop: 12 }}>
            Untrusted uploads — no antivirus scanning in v1.
          </p>
        ) : null}
      </Dialog>
    );
  }

  const maxExpiry = policy.maxExpiryDays;
  const expiryAllowed = (value: number | null) =>
    maxExpiry === null || (value !== null && value <= maxExpiry);
  const allowedNumericExpiries = [1, 7, 30].filter(expiryAllowed);
  const defaultExpiry: number | null = expiryAllowed(7)
    ? 7
    : allowedNumericExpiries.length > 0
      ? Math.max(...allowedNumericExpiries)
      : expiryAllowed(null)
        ? null
        : 1;
  const effectiveExpiry =
    expiryChoice === undefined ? defaultExpiry : expiryChoice;

  const downloadAllowed = policy.allowedKinds.includes("download");
  const dropAllowedByPolicy = policy.allowedKinds.includes("drop");
  const dropAllowedForTarget = entry.isDir;
  const dropAllowed = dropAllowedByPolicy && dropAllowedForTarget;
  const effectiveKind: "download" | "drop" =
    kindChoice ?? (downloadAllowed ? "download" : dropAllowed ? "drop" : "download");
  const kindAllowed =
    effectiveKind === "download" ? downloadAllowed : dropAllowed;
  const passwordMissing =
    policy.passwordRequired && password.length === 0;
  const submitDisabled =
    submitting || targetInvalid || !kindAllowed || passwordMissing;

  const submit = async () => {
    if (submitDisabled) return;
    setSubmitting(true);
    setSubmitError(null);
    setDenial(null);
    try {
      const result = await api.clientSubmitLinkRequest(
        host.magicDnsName,
        share,
        target,
        effectiveKind,
        effectiveExpiry,
        password.length > 0 ? password : null,
      );
      if (result.granted && result.request) {
        setGranted(result.request);
        onGranted();
      } else {
        setDenial(
          result.message || "The Host refused this Link Request.",
        );
      }
    } catch (error) {
      setSubmitError(submitErrorCopy(error));
    } finally {
      setSubmitting(false);
    }
  };

  const maxExpiryHint =
    maxExpiry !== null
      ? `This Shared Folder allows expiry up to ${maxExpiry} ${
          maxExpiry === 1 ? "day" : "days"
        }.`
      : null;

  return (
    <Dialog
      titleId={titleId}
      onEscape={submitting ? undefined : onClose}
    >
      <h2 id={titleId} className="dialog-title">
        Request a link
      </h2>
      <p className="dialog-body">
        Target: {displayTarget} · {humanShareLabel(share)}
      </p>
      <p className="dialog-body" style={{ marginTop: 8 }}>
        Choose what people outside your Tailnet can do with this item. Only
        options the Host allows are available.
      </p>
      {targetInvalid ? (
        <div className="error-line" role="alert" style={{ marginTop: 12 }}>
          This item can&apos;t be requested.
        </div>
      ) : null}
      <fieldset className="field" style={{ border: 0, padding: 0, margin: 0 }}>
        <legend className="field-label">Kind</legend>
        <div className="radio-row" role="radiogroup" aria-label="Kind">
          <label
            className={`radio ${effectiveKind === "download" ? "sel" : ""}`}
          >
            <input
              type="radio"
              name="request-kind"
              checked={effectiveKind === "download"}
              disabled={!downloadAllowed || submitting}
              onChange={() => setKindChoice("download")}
            />
            Download Link
          </label>
          <label
            className={`radio ${effectiveKind === "drop" ? "sel" : ""}`}
          >
            <input
              type="radio"
              name="request-kind"
              checked={effectiveKind === "drop"}
              disabled={!dropAllowed || submitting}
              onChange={() => setKindChoice("drop")}
            />
            Drop Link
          </label>
        </div>
        {!downloadAllowed ? (
          <p className="note-line">
            Download Links aren&apos;t allowed for this Shared Folder.
          </p>
        ) : null}
        {!dropAllowedByPolicy ? (
          <p className="note-line">
            Drop Links aren&apos;t allowed for this Shared Folder.
          </p>
        ) : !dropAllowedForTarget ? (
          <p className="note-line">Drop Links are only available for folders.</p>
        ) : null}
        {!downloadAllowed && !dropAllowed ? (
          <p className="note-line">
            No Link kind is available for this item.
          </p>
        ) : null}
      </fieldset>
      <fieldset className="field" style={{ border: 0, padding: 0, margin: 0 }}>
        <legend className="field-label">Expires</legend>
        <div className="radio-row" role="radiogroup" aria-label="Expires">
          {EXPIRY_OPTIONS.map((option) => {
            const allowed = expiryAllowed(option.value);
            return (
              <label
                key={option.label}
                className={`radio ${
                  effectiveExpiry === option.value ? "sel" : ""
                }`}
              >
                <input
                  type="radio"
                  name="request-expiry"
                  checked={effectiveExpiry === option.value}
                  disabled={!allowed || submitting}
                  onChange={() => setExpiryChoice(option.value)}
                />
                {option.label}
              </label>
            );
          })}
        </div>
        {maxExpiryHint ? (
          <p className="note-line">{maxExpiryHint}</p>
        ) : null}
      </fieldset>
      <div className="field">
        <label className="field-label" htmlFor="request-link-password">
          {policy.passwordRequired ? "Password" : "Password (optional)"}
        </label>
        <input
          id="request-link-password"
          className="text-input"
          type="password"
          value={password}
          onChange={(event) => setPassword(event.target.value)}
          disabled={submitting}
          autoComplete="new-password"
          placeholder={
            policy.passwordRequired ? undefined : "Leave blank for no password"
          }
        />
        {policy.passwordRequired ? (
          <p className="note-line">
            This Shared Folder requires a password for Link Requests.
          </p>
        ) : null}
      </div>
      {denial ? (
        <div
          className="inline-panel bad"
          role="alert"
          style={{ marginTop: 12 }}
        >
          <span className="b-tag">Request refused</span>
          <span className="b-msg">{denial}</span>
        </div>
      ) : null}
      {submitError ? (
        <div className="error-line" role="alert" style={{ marginTop: 12 }}>
          {submitError}
        </div>
      ) : null}
      {submitting ? (
        <div className="status-line" role="status">
          <span className="dot warn" />
          Sending request…
        </div>
      ) : null}
      <div className="d-actions">
        <button
          type="button"
          className="btn btn-outline"
          onClick={onClose}
          disabled={submitting}
        >
          Cancel
        </button>
        <button
          type="button"
          className="btn btn-primary"
          onClick={() => void submit()}
          disabled={submitDisabled}
        >
          Send request
        </button>
      </div>
    </Dialog>
  );
}
