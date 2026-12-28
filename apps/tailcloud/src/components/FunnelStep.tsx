import { useEffect, useRef, useState } from "react";

interface FunnelStepProps {
  variant: "approval" | "ports_taken";
  funnelPort: number | null;
  command: string | null;
  checking: boolean;
  recheckFailed: boolean;
  onCopyCommand: (command: string) => Promise<void> | void;
  onRecheck: () => void;
  onLater: () => void;
}

export function FunnelStep({
  variant,
  funnelPort,
  command,
  checking,
  recheckFailed,
  onCopyCommand,
  onRecheck,
  onLater,
}: FunnelStepProps) {
  const [copied, setCopied] = useState(false);
  const timerRef = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (timerRef.current !== null) window.clearTimeout(timerRef.current);
    };
  }, []);

  const handleCopy = async () => {
    if (!command) return;
    try {
      await onCopyCommand(command);
    } catch {
      return;
    }
    setCopied(true);
    if (timerRef.current !== null) window.clearTimeout(timerRef.current);
    timerRef.current = window.setTimeout(() => setCopied(false), 1200);
  };

  return (
    <div className="funnel-screen" role="dialog" aria-modal="true">
      <div className="centred">
        <div className="eyebrow">TailCloud · Public Share Links</div>
        {variant === "approval" ? (
          <>
            <h1 className="onboard-title">Enable public links once</h1>
            <p className="lead">
              Share Links need Tailscale Funnel on this Host. Approve Funnel once
              in your Tailnet; TailCloud picks the first free Funnel port in
              order 443 → 8443 → 10000 and mounts the loopback link server there
              only while active links exist.
            </p>
            <div className="badge ok" style={{ marginBottom: 8 }}>
              Chosen Funnel port: {funnelPort ?? "…"}
            </div>
            <div className="code-field">
              <span className="mono">1.</span>
              <div className="field code" id="funnel-cmd">
                {command ?? "…"}
              </div>
              <button
                type="button"
                className="btn btn-outline btn-sm"
                onClick={() => void handleCopy()}
                disabled={!command}
              >
                {copied ? "Copied" : "Copy command"}
              </button>
            </div>
            <div className="copied" role="status">
              {copied ? "Copied to clipboard" : ""}
            </div>
            <div className="callout">
              <span>
                TailCloud supplies the chosen free Funnel port and the loopback
                link server port. Existing 443/8443 Serve-private handlers stay
                private; no reset command is ever run.
              </span>
            </div>
          </>
        ) : (
          <>
            <h1 className="onboard-title">Public Share Links are unavailable</h1>
            <p className="lead">
              Ports 443, 8443 and 10000 are in use by other services. Free one
              and recheck.
            </p>
            <div className="callout">
              <span>
                TailCloud never touches Serve-private handlers or another
                app&apos;s Funnel mount, and never runs a reset command. Your
                existing Tailscale services are untouched.
              </span>
            </div>
          </>
        )}
        {checking ? (
          <div className="status-line" role="status">
            <span className="dot warn" />
            Checking Funnel access…
          </div>
        ) : null}
        {recheckFailed ? (
          <div className="error-line" role="alert">
            Funnel isn&apos;t enabled for this Tailnet yet.
          </div>
        ) : null}
        <div className="actions">
          <button
            type="button"
            className="btn btn-primary"
            onClick={onRecheck}
            disabled={checking}
          >
            Recheck
          </button>
          <button
            type="button"
            className="btn btn-ghost"
            onClick={onLater}
            disabled={checking}
          >
            Maybe later
          </button>
        </div>
      </div>
    </div>
  );
}
