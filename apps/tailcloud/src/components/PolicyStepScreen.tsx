import { POLICY_SNIPPET } from "../lib/constants";
import { OnboardingLayout } from "./OnboardingLayout";

export interface PolicyRequirement {
  version: string;
  versionSupported: boolean;
  missingAttrs: string[];
}

interface PolicyStepScreenProps {
  requirement: PolicyRequirement;
  checking: boolean;
  recheckFailed: boolean;
  onCopy: () => void;
  onOpenAdmin: () => void;
  onRecheck: () => void;
}

export function PolicyStepScreen({
  requirement,
  checking,
  recheckFailed,
  onCopy,
  onOpenAdmin,
  onRecheck,
}: PolicyStepScreenProps) {
  const version = requirement.version || "unknown";
  return (
    <OnboardingLayout step={3} eyebrow="TAILCLOUD · ONE-TIME SETUP">
      <h1 className="onboard-title">One Tailnet policy change is needed</h1>
      <p className="lead">
        This Host needs Taildrive sharing and access attributes, and your
        Tailnet needs a grant. Only a Tailnet Owner or Admin can apply this.
        Merge these entries into the existing nodeAttrs and grants arrays in
        your tailnet policy file:
      </p>
      <pre className="snippet" aria-label="Tailnet policy snippet">
        {POLICY_SNIPPET}
      </pre>
      <div className="status-line">
        <span className="dot warn" />
        {requirement.versionSupported
          ? "Waiting for Taildrive attributes on this device…"
          : `Tailscale 1.64 or newer is required (found ${version}). Update Tailscale, then recheck.`}
      </div>
      {recheckFailed ? (
        <div className="error-line" role="alert">
          Taildrive policy attributes aren&apos;t active yet. Save the policy
          and recheck.
        </div>
      ) : null}
      <div className="actions">
        <button type="button" className="btn btn-primary" onClick={onCopy}>
          Copy snippet
        </button>
        <button type="button" className="btn btn-outline" onClick={onOpenAdmin}>
          Open admin policy page
        </button>
        <button
          type="button"
          className="btn btn-ghost"
          onClick={onRecheck}
          disabled={checking}
        >
          Recheck
        </button>
      </div>
    </OnboardingLayout>
  );
}
