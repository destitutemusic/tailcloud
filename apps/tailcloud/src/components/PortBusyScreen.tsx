import {
  PORT_BUSY_BODY,
  PORT_BUSY_FOOT,
  PORT_BUSY_TITLE,
} from "../lib/constants";

interface PortBusyScreenProps {
  checking: boolean;
  recheckFailed: boolean;
  onRecheck: () => void;
}

export function PortBusyScreen({
  checking,
  recheckFailed,
  onRecheck,
}: PortBusyScreenProps) {
  return (
    <main className="onboard-screen">
      <div className="onboard">
        <div className="eyebrow">TAILCLOUD · STARTUP ERROR</div>
        <h1 className="onboard-title">{PORT_BUSY_TITLE}</h1>
        <p className="lead">{PORT_BUSY_BODY}</p>
        {checking ? (
          <div className="status-line" role="status">
            <span className="dot bad" />
            Checking port 47800…
          </div>
        ) : null}
        {!checking && recheckFailed ? (
          <div className="error-line" role="alert">
            Port 47800 is still in use.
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
        </div>
        <div className="onboard-foot">{PORT_BUSY_FOOT}</div>
      </div>
    </main>
  );
}
