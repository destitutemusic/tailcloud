import { OnboardingLayout } from "./OnboardingLayout";

interface TailscaleRequiredScreenProps {
  notRunning: boolean;
  checking: boolean;
  recheckFailed: boolean;
  onRecheck: () => void;
  onOpenDownload: () => void;
}

export function TailscaleRequiredScreen({
  notRunning,
  checking,
  recheckFailed,
  onRecheck,
  onOpenDownload,
}: TailscaleRequiredScreenProps) {
  return (
    <OnboardingLayout step={2} eyebrow="TAILCLOUD · REQUIREMENTS">
      <h1 className="onboard-title">Tailscale is required</h1>
      <p className="lead">
        TailCloud uses your Tailnet to reach your other devices. Install
        Tailscale and sign in, then check again.
      </p>
      {notRunning ? (
        <div className="picker-box">
          <span className="pb-icon" aria-hidden="true">
            <svg
              viewBox="0 0 20 20"
              className="size-4"
              fill="none"
              stroke="currentColor"
              strokeWidth="1.6"
            >
              <path d="M10 2.5 18 17H2z" />
              <path d="M10 8v4M10 14.5v.3" />
            </svg>
          </span>
          <p className="note-line">
            Tailscale isn&apos;t running. Start Tailscale, then check again.
          </p>
        </div>
      ) : null}
      <div className="actions">
        <button type="button" className="btn btn-outline" onClick={onOpenDownload}>
          Open tailscale.com/download
        </button>
        <button
          type="button"
          className="btn btn-primary"
          onClick={onRecheck}
          disabled={checking}
        >
          Recheck
        </button>
      </div>
      {checking ? (
        <div className="status-line" role="status">
          <span className="dot warn" />
          Checking Tailscale…
        </div>
      ) : null}
      {!checking && recheckFailed ? (
        <div className="error-line" role="alert">
          Tailscale is still not available.
        </div>
      ) : null}
    </OnboardingLayout>
  );
}
