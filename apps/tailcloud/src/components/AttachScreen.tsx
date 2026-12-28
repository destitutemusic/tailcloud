import { OnboardingLayout } from "./OnboardingLayout";

interface AttachScreenProps {
  onChoose: () => void;
  onNotNow: () => void;
  attachingFolderName: string | null;
  error: string | null;
  busy: boolean;
}

export function AttachScreen({
  onChoose,
  onNotNow,
  attachingFolderName,
  error,
  busy,
}: AttachScreenProps) {
  return (
    <OnboardingLayout step={3} eyebrow="TAILCLOUD · STEP 3 OF 4">
      <h1 className="onboard-title">Attach a folder</h1>
      <p className="lead">
        Choose a folder on this computer. It becomes a Shared Folder on your
        Tailnet — its files stay where they are.
      </p>
      <div className="picker-box">
        <span className="pb-icon" aria-hidden="true">
          <svg
            viewBox="0 0 20 20"
            className="size-4"
            fill="none"
            stroke="currentColor"
            strokeWidth="1.5"
          >
            <path d="M2.5 5.5h5l1.5 1.8h8.5v7.2H2.5z" />
          </svg>
        </span>
        <div>
          <div className="picker-title">Choose a folder on this computer</div>
          <div className="note-line" style={{ marginTop: 4 }}>
            Opens your system&apos;s folder picker. TailCloud creates the
            Taildrive share automatically; you never type a command.
          </div>
        </div>
      </div>
      <p className="note-line">
        Share names use lowercase letters, _, spaces and (). Other characters
        become _.
      </p>
      {attachingFolderName ? (
        <div className="status-line" role="status">
          <span className="dot warn" />
          Creating the Taildrive share for {attachingFolderName}…
        </div>
      ) : null}
      {error ? (
        <div className="error-line" role="alert">
          {error}
        </div>
      ) : null}
      <div className="actions">
        <button
          type="button"
          className="btn btn-primary"
          onClick={onChoose}
          disabled={busy}
        >
          Choose folder…
        </button>
        <button
          type="button"
          className="btn btn-ghost"
          onClick={onNotNow}
          disabled={busy}
        >
          Not now
        </button>
      </div>
    </OnboardingLayout>
  );
}
