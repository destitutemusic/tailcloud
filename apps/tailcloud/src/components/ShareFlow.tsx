import { useEffect, useRef, useState } from "react";
import {
  api,
  isCommandError,
  type FileEntry,
  type FunnelStatus,
  type ShareLink,
  type SharedFolder,
} from "../lib/bridge";
import { Dialog } from "./Dialog";
import { FunnelStep } from "./FunnelStep";

type ShareStep =
  | "choice"
  | "form"
  | "creating"
  | "created"
  | "error"
  | "unsupported-platform"
  | "funnel"
  | "host-offline";

interface ShareFlowProps {
  folder: SharedFolder;
  entry: FileEntry;
  onClose: () => void;
  onCreated: () => void;
  onOpenLinks: () => void;
}

const EXPIRY_OPTIONS: Array<{ label: string; value: number | null }> = [
  { label: "1 day", value: 1 },
  { label: "7 days", value: 7 },
  { label: "30 days", value: 30 },
  { label: "Never", value: null },
];

export function ShareFlow({
  folder,
  entry,
  onClose,
  onCreated,
  onOpenLinks,
}: ShareFlowProps) {
  const [step, setStep] = useState<ShareStep>("choice");
  const [kind, setKind] = useState<"download" | "drop">("download");
  const [label, setLabel] = useState("");
  const [password, setPassword] = useState("");
  const [expiryDays, setExpiryDays] = useState<number | null>(7);
  const [createdLink, setCreatedLink] = useState<ShareLink | null>(null);
  const [funnel, setFunnel] = useState<FunnelStatus | null>(null);
  const [funnelVariant, setFunnelVariant] = useState<"approval" | "ports_taken">(
    "approval",
  );
  const [checkingFunnel, setCheckingFunnel] = useState(false);
  const [recheckFailed, setRecheckFailed] = useState(false);
  const [copied, setCopied] = useState(false);
  const [copiedMessage, setCopiedMessage] = useState("");
  const copyTimerRef = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (copyTimerRef.current !== null) window.clearTimeout(copyTimerRef.current);
    };
  }, []);

  const applyFunnelStatus = (status: FunnelStatus) => {
    setFunnel(status);
    if (status.state === "ready") {
      setStep("form");
      return;
    }
    if (status.state === "ports_taken") {
      setFunnelVariant("ports_taken");
    } else {
      setFunnelVariant("approval");
    }
    setStep("funnel");
  };

  const handleCheckFunnel = async () => {
    if (checkingFunnel) return;
    setCheckingFunnel(true);
    setRecheckFailed(false);
    try {
      const status = await api.getFunnelStatus();
      applyFunnelStatus(status);
    } catch (error) {
      if (isCommandError(error) && error.code === "unsupported_platform") {
        setStep("unsupported-platform");
      } else if (isCommandError(error) && error.code === "tailscale_unavailable") {
        setStep("host-offline");
      } else {
        setStep("error");
      }
    } finally {
      setCheckingFunnel(false);
    }
  };

  const handleFunnelRecheck = async () => {
    if (checkingFunnel) return;
    setCheckingFunnel(true);
    setRecheckFailed(false);
    try {
      const status = await api.getFunnelStatus();
      setFunnel(status);
      if (status.state === "ready") {
        setStep("form");
      } else if (status.state === "ports_taken") {
        setFunnelVariant("ports_taken");
      } else {
        setFunnelVariant("approval");
        setRecheckFailed(true);
      }
    } catch (error) {
      if (isCommandError(error) && error.code === "unsupported_platform") {
        setStep("unsupported-platform");
      } else if (isCommandError(error) && error.code === "tailscale_unavailable") {
        setStep("host-offline");
      } else {
        setRecheckFailed(true);
      }
    } finally {
      setCheckingFunnel(false);
    }
  };

  const submitCreate = async () => {
    setStep("creating");
    try {
      const create = kind === "drop" ? api.createDropLink : api.createShareLink;
      const created = await create(
        folder.sharedFolderId,
        entry.name,
        label.trim() ? label.trim() : null,
        expiryDays,
        password.length > 0 ? password : null,
      );
      setCreatedLink(created);
      setStep("created");
      onCreated();
    } catch (error) {
      const code = isCommandError(error) ? error.code : "";
      if (code === "unsupported_platform") {
        setStep("unsupported-platform");
        return;
      }
      if (code === "tailscale_unavailable") {
        setStep("host-offline");
        return;
      }
      if (
        code === "funnel_approval_required" ||
        code === "funnel_ports_taken" ||
        code === "funnel_error"
      ) {
        try {
          const status = await api.getFunnelStatus();
          setFunnel(status);
          if (status.state === "ready") {
            setStep("error");
            return;
          }
          applyFunnelStatus(status);
          return;
        } catch {
          // Fall through to the generic creation failure.
        }
      }
      setStep("error");
    }
  };

  const handleCopyLink = async () => {
    if (!createdLink?.url) return;
    try {
      await api.copyText(createdLink.url);
    } catch {
      return;
    }
    setCopied(true);
    setCopiedMessage("Copied to clipboard");
    if (copyTimerRef.current !== null) window.clearTimeout(copyTimerRef.current);
    copyTimerRef.current = window.setTimeout(() => setCopied(false), 1200);
  };

  const isDrop = kind === "drop";

  if (step === "funnel") {
    return (
      <FunnelStep
        variant={funnelVariant}
        funnelPort={funnel?.funnelPort ?? null}
        command={funnel?.command ?? null}
        checking={checkingFunnel}
        recheckFailed={recheckFailed}
        onCopyCommand={(text) => api.copyText(text)}
        onRecheck={() => void handleFunnelRecheck()}
        onLater={onClose}
      />
    );
  }

  if (step === "choice") {
    const titleId = "share-choice-title";
    return (
      <Dialog titleId={titleId} onEscape={checkingFunnel ? undefined : onClose}>
        <h2 id={titleId} className="dialog-title">
          Share {entry.name}
        </h2>
        <p className="dialog-body">
          Choose what people outside your Tailnet can do with this item.
        </p>
        <div className="choice">
          <div className="c-body">
            <div className="c-title">Download Link</div>
            <div className="c-sub">
              Recipients can download this file or folder.
            </div>
          </div>
          <button
            type="button"
            className="btn btn-primary btn-sm"
            onClick={() => {
              setKind("download");
              void handleCheckFunnel();
            }}
            disabled={checkingFunnel}
          >
            Download Link
          </button>
        </div>
        <div className="choice">
          <div className="c-body">
            <div className="c-title">Drop Link</div>
            <div className="c-sub">
              Recipients can upload files into a folder without seeing its
              contents.
            </div>
          </div>
          <button
            type="button"
            className="btn btn-outline btn-sm"
            onClick={() => {
              setKind("drop");
              void handleCheckFunnel();
            }}
            disabled={!entry.isDir || checkingFunnel}
          >
            Drop Link
          </button>
        </div>
        <p className="note-line" style={{ marginTop: 12 }}>
          Request a link is available to Clients in TailCloud when the Host
          Owner enables Link Requests for a Shared Folder.
        </p>
        {checkingFunnel ? (
          <div className="status-line" role="status">
            <span className="dot warn" />
            Checking Funnel access…
          </div>
        ) : null}
        <div className="d-actions">
          <button
            type="button"
            className="btn btn-outline"
            onClick={onClose}
            disabled={checkingFunnel}
          >
            Cancel
          </button>
        </div>
      </Dialog>
    );
  }

  if (step === "form") {
    const titleId = "create-link-title";
    return (
      <Dialog titleId={titleId} onEscape={onClose}>
        <h2 id={titleId} className="dialog-title">
          {isDrop ? "Create a Drop Link" : "Create a Download Link"}
        </h2>
        <p className="dialog-body">
          Target: {entry.name}
          {isDrop ? "/" : ""} · {folder.name}
        </p>
        {isDrop ? (
          <p className="dialog-body" style={{ marginTop: 8 }}>
            Recipients can upload files into {entry.name}. They cannot see what
            is already in the folder. Uploads are untrusted — no antivirus
            scanning in v1.
          </p>
        ) : null}
        <div className="field">
          <label className="field-label" htmlFor="share-link-label">
            Label (optional)
          </label>
          <input
            id="share-link-label"
            className="text-input"
            type="text"
            placeholder={isDrop ? "e.g. Drop files here" : "e.g. Q3 report for Alex"}
            value={label}
            onChange={(event) => setLabel(event.target.value)}
            autoFocus
            autoComplete="off"
          />
        </div>
        <div className="field">
          <div className="field-label" id="share-expiry-label">
            Expires
          </div>
          <div
            className="radio-row"
            role="radiogroup"
            aria-labelledby="share-expiry-label"
          >
            {EXPIRY_OPTIONS.map((option) => (
              <label
                key={option.label}
                className={`radio ${expiryDays === option.value ? "sel" : ""}`}
              >
                <input
                  type="radio"
                  name="share-expiry"
                  checked={expiryDays === option.value}
                  onChange={() => setExpiryDays(option.value)}
                />
                {option.label}
              </label>
            ))}
          </div>
        </div>
        <div className="field">
          <label className="field-label" htmlFor="share-link-password">
            Password (optional)
          </label>
          <input
            id="share-link-password"
            className="text-input"
            type="password"
            placeholder="Leave blank for no password"
            value={password}
            onChange={(event) => setPassword(event.target.value)}
            autoComplete="new-password"
          />
        </div>
        <div className="callout">
          <span>
            <strong>This link only works while this Host is online.</strong> If
            TailCloud or this computer goes offline, recipients see an error —
            files are not queued or relayed.
          </span>
        </div>
        <div className="d-actions">
          <button type="button" className="btn btn-outline" onClick={onClose}>
            Cancel
          </button>
          <button
            type="button"
            className="btn btn-primary"
            onClick={() => void submitCreate()}
          >
            Create link
          </button>
        </div>
      </Dialog>
    );
  }

  if (step === "creating") {
    const titleId = "create-link-loading-title";
    return (
      <Dialog titleId={titleId}>
        <h2 id={titleId} className="dialog-title">
          {isDrop ? "Create a Drop Link" : "Create a Download Link"}
        </h2>
        <p className="dialog-body">
          Target: {entry.name}
          {isDrop ? "/" : ""} · {folder.name}
        </p>
        <div className="status-line" role="status">
          <span className="dot warn" />
          Creating Share Link…
        </div>
        <div className="d-actions">
          <button type="button" className="btn btn-outline" disabled>
            Cancel
          </button>
        </div>
      </Dialog>
    );
  }

  if (step === "created" && createdLink) {
    const titleId = "share-created-title";
    return (
      <Dialog titleId={titleId} onEscape={onClose}>
        <h2 id={titleId} className="dialog-title">
          Share Link created
        </h2>
        <div className="field">
          <label className="field-label" htmlFor="share-link-url">
            Link
          </label>
          <input
            id="share-link-url"
            className="text-input mono"
            type="text"
            readOnly
            value={createdLink.url}
          />
        </div>
        <div className="created-actions">
          <button
            type="button"
            className="btn btn-primary"
            onClick={() => void handleCopyLink()}
          >
            {copied ? "Copied" : "Copy link"}
          </button>
          <button type="button" className="btn btn-ghost" onClick={onClose}>
            Done
          </button>
        </div>
        <div className="copied" role="status">
          {copiedMessage}
        </div>
        <div className="callout">
          <span>
            <strong>This link only works while this Host is online.</strong> It
            is active until it expires or you revoke it.
          </span>
        </div>
        {isDrop ? (
          <p className="note-line" style={{ marginTop: 12 }}>
            Untrusted uploads — no antivirus scanning in v1.
          </p>
        ) : null}
        <div className="d-actions">
          <button
            type="button"
            className="btn btn-outline"
            onClick={onOpenLinks}
          >
            Open Links tab
          </button>
        </div>
      </Dialog>
    );
  }

  if (step === "unsupported-platform") {
    const titleId = "share-unsupported-platform-title";
    return (
      <Dialog titleId={titleId} danger onEscape={onClose}>
        <h2 id={titleId} className="dialog-title">
          Public links aren&apos;t supported on this platform
        </h2>
        <p className="dialog-body">
          TailCloud can create public Share Links only on Windows, macOS and
          Linux Hosts with Tailscale ServeConfig support.
        </p>
        <div className="d-actions">
          <button
            type="button"
            className="btn btn-outline"
            onClick={onClose}
          >
            Close
          </button>
        </div>
      </Dialog>
    );
  }

  if (step === "host-offline") {
    const titleId = "host-offline-title";
    return (
      <Dialog titleId={titleId} danger onEscape={onClose}>
        <h2 id={titleId} className="dialog-title">
          This Host is offline
        </h2>
        <p className="dialog-body">
          A Share Link won&apos;t work until TailCloud and Tailscale are running
          on this Host. Recipients see a browser/Tailscale error or 502 — there
          is no queueing or relay fallback.
        </p>
        {checkingFunnel ? (
          <div className="status-line" role="status">
            <span className="dot warn" />
            Checking Funnel access…
          </div>
        ) : null}
        <div className="d-actions">
          <button
            type="button"
            className="btn btn-primary"
            onClick={() => void handleCheckFunnel()}
            disabled={checkingFunnel}
          >
            Recheck
          </button>
          <button
            type="button"
            className="btn btn-outline"
            onClick={onClose}
            disabled={checkingFunnel}
          >
            Cancel
          </button>
        </div>
      </Dialog>
    );
  }

  const errorTitleId = "share-error-title";
  return (
    <Dialog titleId={errorTitleId} danger onEscape={onClose}>
      <h2 id={errorTitleId} className="dialog-title">
        Couldn&apos;t create the Share Link
      </h2>
      <p className="dialog-body">
        Check that Tailscale Funnel is enabled and a Funnel port is available,
        then try again.
      </p>
      <div className="error-line">No relay fallback and no automatic port switch.</div>
      <div className="d-actions">
        <button type="button" className="btn btn-outline" onClick={onClose}>
          Cancel
        </button>
        <button
          type="button"
          className="btn btn-primary"
          onClick={() => void submitCreate()}
        >
          Try again
        </button>
      </div>
    </Dialog>
  );
}
