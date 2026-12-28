import { OnboardingLayout } from "./OnboardingLayout";

interface WelcomeScreenProps {
  onGetStarted: () => void;
  busy?: boolean;
}

/** First-run Welcome screen (docs/design/v1-user-flows.md §1). */
export function WelcomeScreen({ onGetStarted, busy = false }: WelcomeScreenProps) {
  return (
    <OnboardingLayout step={1} eyebrow="TAILCLOUD · FIRST RUN">
      <h1 className="onboard-title serif">
        Your folders, on your other devices.
      </h1>
      <p className="lead">
        TailCloud shares folders on this computer with your Tailnet, and lets
        you send files to people outside it with a link.
      </p>
      <div className="actions">
        <button
          type="button"
          className="btn btn-primary"
          onClick={onGetStarted}
          disabled={busy}
        >
          Get started
        </button>
      </div>
      <div className="onboard-foot">
        Requires Tailscale. No accounts, no telemetry, nothing uploaded to us.
      </div>
    </OnboardingLayout>
  );
}
