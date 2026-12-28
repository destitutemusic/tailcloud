function CloudMark() {
  return (
    <svg
      aria-hidden="true"
      viewBox="0 0 64 64"
      className="size-8"
      fill="currentColor"
    >
      <path d="M20 46a12 12 0 0 1 1.7-23.9A15 15 0 0 1 50 27.4 9.5 9.5 0 0 1 48 46Z" />
      <path
        d="M32 32v10m0 0-4.5-4.5M32 42l4.5-4.5"
        fill="none"
        strokeWidth="3"
        strokeLinecap="round"
        strokeLinejoin="round"
        className="stroke-slate-900 dark:stroke-slate-100"
      />
    </svg>
  );
}

/** First-run Welcome screen (docs/design/v1-user-flows.md §1). */
export function WelcomeScreen() {
  return (
    <main className="flex min-h-screen items-center justify-center bg-slate-50 px-6 py-16 text-slate-900 dark:bg-slate-950 dark:text-slate-100">
      <div className="w-full max-w-lg text-center">
        <div className="mx-auto mb-8 flex size-16 items-center justify-center rounded-2xl bg-slate-900 text-slate-100 shadow-sm dark:bg-slate-100 dark:text-slate-900">
          <CloudMark />
        </div>
        <h1 className="text-4xl font-semibold tracking-tight">TailCloud</h1>
        <p className="mt-4 text-lg leading-8 text-slate-600 dark:text-slate-300">
          Turn a folder on this computer into your private cloud — reachable
          from your devices on Tailscale, shareable by link.
        </p>
        <button
          type="button"
          className="mt-10 inline-flex items-center justify-center rounded-lg bg-slate-900 px-6 py-3 text-base font-medium text-white shadow-sm transition-colors hover:bg-slate-700 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-slate-900 dark:bg-slate-100 dark:text-slate-950 dark:hover:bg-slate-300 dark:focus-visible:outline-slate-100"
        >
          Get started
        </button>
      </div>
    </main>
  );
}
