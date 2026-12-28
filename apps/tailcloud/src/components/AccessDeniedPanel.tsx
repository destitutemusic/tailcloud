import { useState } from "react";
import { POLICY_SNIPPET } from "../lib/constants";

interface AccessDeniedPanelProps {
  onRetry: () => void;
  onBackToDevices: () => void;
  onCopySnippet: () => void;
  onOpenAdmin: () => void;
}

export function AccessDeniedPanel({
  onRetry,
  onBackToDevices,
  onCopySnippet,
  onOpenAdmin,
}: AccessDeniedPanelProps) {
  const [showSnippet, setShowSnippet] = useState(false);
  return (
    <>
      <div className="inline-panel bad" role="alert">
        <span className="b-tag">Permission</span>
        <span className="b-msg">
          <strong>Not permitted to read this Host&apos;s Shared Folders</strong>
          <br />
          <span className="muted">
            This Device is not permitted to read the Host&apos;s Shared Folders.
            The Host Owner needs to add the member-only Tailnet policy grant
            shown in the Host&apos;s setup step, then save the policy.
          </span>
        </span>
        <button
          type="button"
          className="btn btn-outline btn-sm"
          onClick={onRetry}
        >
          Retry
        </button>
      </div>
      <div className="placeholder">
        <span className="badge bad">Access denied</span>
        <h3>Policy grant required</h3>
        <p>
          This is a permission decision, not an empty folder and not a temporary
          connection problem. Ask the Host Owner to merge the member-only{" "}
          <span className="mono">nodeAttrs</span> and{" "}
          <span className="mono">grants</span> entries from the Host&apos;s
          guided setup step into the Tailnet policy file.
        </p>
        <div className="placeholder-actions">
          <button
            type="button"
            className="btn btn-outline btn-sm"
            onClick={onBackToDevices}
          >
            ← Back to Devices
          </button>
          <button
            type="button"
            className="btn btn-ghost btn-sm"
            onClick={() => setShowSnippet((visible) => !visible)}
          >
            {showSnippet
              ? "Hide policy snippet"
              : "View policy snippet (Host setup)"}
          </button>
        </div>
        {showSnippet ? (
          <div className="policy-hint">
            <pre className="snippet" aria-label="Tailnet policy snippet">
              {POLICY_SNIPPET}
            </pre>
            <div className="placeholder-actions">
              <button
                type="button"
                className="btn btn-primary btn-sm"
                onClick={onCopySnippet}
              >
                Copy snippet
              </button>
              <button
                type="button"
                className="btn btn-outline btn-sm"
                onClick={onOpenAdmin}
              >
                Open admin policy page
              </button>
            </div>
          </div>
        ) : null}
      </div>
    </>
  );
}
