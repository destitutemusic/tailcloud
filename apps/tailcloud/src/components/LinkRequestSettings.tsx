import { useEffect, useRef, useState } from "react";
import { api, type LinkRequestPolicy } from "../lib/bridge";

interface LinkRequestSettingsProps {
  sharedFolderId: string;
}

const MAX_EXPIRY_OPTIONS: Array<{ label: string; value: number | null }> = [
  { label: "1 day", value: 1 },
  { label: "7 days", value: 7 },
  { label: "30 days", value: 30 },
  { label: "No maximum", value: null },
];

export function LinkRequestSettings({ sharedFolderId }: LinkRequestSettingsProps) {
  const [policy, setPolicy] = useState<LinkRequestPolicy | null>(null);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState(false);
  const [pending, setPending] = useState(false);
  const [saveError, setSaveError] = useState<string | null>(null);
  const requestRef = useRef(0);

  useEffect(() => {
    const requestId = ++requestRef.current;
    api
      .getLinkRequestPolicy(sharedFolderId)
      .then((next) => {
        if (requestId !== requestRef.current) return;
        setPolicy(next);
        setLoadError(false);
      })
      .catch(() => {
        if (requestId !== requestRef.current) return;
        setLoadError(true);
      })
      .finally(() => {
        if (requestId === requestRef.current) setLoading(false);
      });
  }, [sharedFolderId]);

  const retryLoad = () => {
    const requestId = ++requestRef.current;
    setLoading(true);
    setLoadError(false);
    setSaveError(null);
    api
      .getLinkRequestPolicy(sharedFolderId)
      .then((next) => {
        if (requestId !== requestRef.current) return;
        setPolicy(next);
      })
      .catch(() => {
        if (requestId !== requestRef.current) return;
        setLoadError(true);
      })
      .finally(() => {
        if (requestId === requestRef.current) setLoading(false);
      });
  };

  const save = async (next: LinkRequestPolicy) => {
    if (pending) return;
    setPending(true);
    setSaveError(null);
    try {
      const saved = await api.setLinkRequestPolicy(
        sharedFolderId,
        next.requestsEnabled,
        next.allowedKinds,
        next.maxExpiryDays,
        next.passwordRequired,
      );
      setPolicy(saved);
    } catch {
      setSaveError("Couldn't save Link Request settings. Try again.");
    } finally {
      setPending(false);
    }
  };

  const toggleKind = (kind: string) => {
    if (!policy) return;
    const checked = policy.allowedKinds.includes(kind);
    if (checked && policy.allowedKinds.length === 1) return;
    const allowedKinds = checked
      ? policy.allowedKinds.filter((item) => item !== kind)
      : [...policy.allowedKinds, kind];
    void save({ ...policy, allowedKinds });
  };

  if (loading && !policy) {
    return (
      <div className="status-line" role="status" style={{ marginTop: 0 }}>
        <span className="dot warn" />
        Loading Link Request settings…
      </div>
    );
  }

  if (loadError || !policy) {
    return (
      <section className="section-block" aria-label="Link Requests">
        <div className="sect-head">
          <h2>Link Requests</h2>
        </div>
        <div className="inline-panel bad" role="alert">
          <span className="b-tag">Link Requests</span>
          <span className="b-msg">
            <strong>Couldn&apos;t load Link Request settings</strong>
          </span>
          <button
            type="button"
            className="btn btn-outline btn-sm"
            onClick={retryLoad}
          >
            Retry
          </button>
        </div>
      </section>
    );
  }

  return (
    <section
      className="section-block link-request-settings"
      aria-label="Link Requests"
      style={{ marginTop: 26, marginBottom: 0 }}
    >
      <div className="sect-head">
        <h2>Link Requests</h2>
        <span className="meta">PER SHARED FOLDER</span>
      </div>
      <div className="card">
        <div className="setting">
          <div className="s-text">
            <div className="s-title">Allow Client Link Requests</div>
            <div className="s-sub">
              Clients on your Tailnet can request Share Links for this Shared
              Folder. Requests are off by default.
            </div>
          </div>
          <button
            type="button"
            role="switch"
            aria-label="Allow Client Link Requests"
            aria-checked={policy.requestsEnabled}
            className={`toggle ${policy.requestsEnabled ? "" : "off"}`}
            onClick={() =>
              void save({ ...policy, requestsEnabled: !policy.requestsEnabled })
            }
            disabled={pending}
          />
        </div>
        {policy.requestsEnabled ? (
          <>
            <div className="setting">
              <div className="s-text">
                <div className="s-title">Allowed kinds</div>
                <div className="s-sub">
                  Which Share Links Clients may request. Download only by
                  default.
                </div>
                <div className="radio-row" style={{ marginTop: 10 }}>
                  {[
                    { value: "download", label: "Download" },
                    { value: "drop", label: "Drop" },
                  ].map((option) => {
                    const checked = policy.allowedKinds.includes(option.value);
                    const lastChecked =
                      checked && policy.allowedKinds.length === 1;
                    return (
                      <label
                        key={option.value}
                        className={`radio ${checked ? "sel" : ""}`}
                      >
                        <input
                          type="checkbox"
                          checked={checked}
                          onChange={() => toggleKind(option.value)}
                          disabled={pending || lastChecked}
                        />
                        {option.label}
                      </label>
                    );
                  })}
                </div>
              </div>
            </div>
            <div className="setting">
              <div className="s-text">
                <div className="s-title">Maximum expiry</div>
                <div className="s-sub">
                  The longest expiry a Client may request. 7 days by default.
                </div>
                <select
                  className="text-input"
                  style={{ marginTop: 10, maxWidth: 240 }}
                  aria-label="Maximum expiry"
                  value={
                    policy.maxExpiryDays === null
                      ? "none"
                      : String(policy.maxExpiryDays)
                  }
                  onChange={(event) => {
                    const value = event.target.value;
                    void save({
                      ...policy,
                      maxExpiryDays: value === "none" ? null : Number(value),
                    });
                  }}
                  disabled={pending}
                >
                  {MAX_EXPIRY_OPTIONS.map((option) => (
                    <option
                      key={option.label}
                      value={
                        option.value === null ? "none" : String(option.value)
                      }
                    >
                      {option.label}
                    </option>
                  ))}
                </select>
              </div>
            </div>
            <div className="setting">
              <div className="s-text">
                <div className="s-title">Require a password</div>
                <div className="s-sub">
                  Clients must choose a password for each requested Share Link.
                </div>
              </div>
              <button
                type="button"
                role="switch"
                aria-label="Require a password"
                aria-checked={policy.passwordRequired}
                className={`toggle ${policy.passwordRequired ? "" : "off"}`}
                onClick={() =>
                  void save({
                    ...policy,
                    passwordRequired: !policy.passwordRequired,
                  })
                }
                disabled={pending}
              />
            </div>
          </>
        ) : null}
      </div>
      {pending ? (
        <div className="status-line" role="status">
          <span className="dot warn" />
          Saving Link Request settings…
        </div>
      ) : null}
      {saveError ? (
        <div className="error-line" role="alert">
          {saveError}
        </div>
      ) : null}
    </section>
  );
}
