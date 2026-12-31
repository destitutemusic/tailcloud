import { invoke } from "@tauri-apps/api/core";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import App from "./App";
import { formatDisplayTime } from "./lib/links";
import type {
  Bootstrap,
  FileEntry,
  FunnelStatus,
  HostInfo,
  LinkRequestItem,
  LinkRequestPolicy,
  Readiness,
  ShareLink,
  SharedFolder,
} from "./lib/bridge";
import {
  ADMIN_POLICY_URL,
  ATTACH_ERROR_COPY,
  POLICY_SNIPPET,
  PORT_BUSY_BODY,
  PORT_BUSY_FOOT,
  PORT_BUSY_TITLE,
  REMOVE_ERROR_COPY,
  TAILSCALE_DOWNLOAD_URL,
} from "./lib/constants";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
}));

const mockedInvoke = vi.mocked(invoke);

type Handler = (args: Record<string, unknown> | undefined) => unknown;

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

function bootstrap(overrides: Partial<Bootstrap> = {}): Bootstrap {
  const tailscaleAvailable = overrides.tailscaleAvailable ?? false;
  return {
    startScreen: "welcome",
    folders: [],
    settings: { launchAtLogin: true, alertsEnabled: true, autoUpdateEnabled: true },
    tailscaleAvailable,
    tailscaleState: tailscaleAvailable ? "connected" : "missing",
    hostService: "stopped",
    hosts: [],
    ...overrides,
  };
}

const ready: Readiness = { state: "ready", version: "1.104.7" };

const defaultHandlers: Record<string, Handler> = {
  discover_hosts: () => [],
  ensure_host_service: () => ({ state: "stopped" }),
  list_share_links: () => [],
  client_list_link_requests: () => [],
  mobile_take_shared_files: () => [],
  get_update_status: () => ({ state: "idle", currentVersion: "0.1.0" }),
  get_link_request_policy: (args) => ({
    sharedFolderId: String(args?.sharedFolderId ?? "documents"),
    requestsEnabled: false,
    allowedKinds: ["download"],
    maxExpiryDays: 7,
    passwordRequired: false,
  }),
};

function mockInvoke(handlers: Record<string, Handler>) {
  mockedInvoke.mockImplementation(async (command: string, args?: unknown) => {
    const handler = handlers[command] ?? defaultHandlers[command];
    if (!handler) {
      throw new Error(`Unexpected command: ${command}`);
    }
    return handler(args as Record<string, unknown> | undefined);
  });
}

function hostInfo(overrides: Partial<HostInfo> = {}): HostInfo {
  return {
    nodeId: "n-peer",
    displayName: "Peer Host",
    magicDnsName: "peer-host.example.ts.net",
    online: true,
    lastSeen: Math.floor(Date.now() / 1000),
    ...overrides,
  };
}

function callsTo(command: string) {
  return mockedInvoke.mock.calls.filter(([name]) => name === command);
}

function fileEntry(overrides: Partial<FileEntry> = {}) {
  return {
    name: "notes.md",
    isDir: false,
    size: 14 * 1024,
    modified: "26 Dec, 11:08",
    ...overrides,
  };
}

function shareLink(overrides: Partial<ShareLink> = {}): ShareLink {
  const now = Math.floor(Date.now() / 1000);
  return {
    id: "lnk-1",
    kind: "download",
    sharedFolderId: "documents",
    target: "Q3 report.pdf",
    targetKind: "file",
    label: "Q3 report for Alex",
    expiryDays: 7,
    createdAt: now,
    expiresAt: now + 6 * 86_400 + 12 * 3600,
    revoked: false,
    passwordSet: false,
    status: "active",
    url: "https://host.example.ts.net:10000/s/token-one",
    requestedBy: null,
    lastActivityAt: now,
    ...overrides,
  };
}

function linkRequestPolicy(
  overrides: Partial<LinkRequestPolicy> = {},
): LinkRequestPolicy {
  return {
    sharedFolderId: "my folder (1)",
    requestsEnabled: true,
    allowedKinds: ["download", "drop"],
    maxExpiryDays: 7,
    passwordRequired: false,
    ...overrides,
  };
}

function linkRequestItem(
  overrides: Partial<LinkRequestItem> = {},
): LinkRequestItem {
  const now = Math.floor(Date.now() / 1000);
  const expires = new Date((now + 7 * 86_400 + 30) * 1000)
    .toISOString()
    .replace(/\.\d{3}Z$/, "Z");
  const base = {
    id: "req-1",
    sharedFolderId: "my folder (1)",
    target: "notes.md",
    kind: "download",
    expiryDays: 7 as number | null,
    passwordSet: false,
    status: "active" as const,
    createdAt: "2026-12-29T05:00:00Z",
    expiresAt: expires,
    requestedBy: "alice@example.com",
    shareLink: {
      token: "request-token-1",
      path: "/s/request-token-1",
      kind: "download",
      sharedFolderId: "my folder (1)",
      target: "notes.md",
      expiryDays: 7 as number | null,
      status: "active" as const,
      expiresAt: expires,
      url: "https://host.example.ts.net/s/request-token-1",
    },
  };
  const merged = { ...base, ...overrides };
  if (overrides.shareLink) {
    merged.shareLink = { ...base.shareLink, ...overrides.shareLink };
  } else {
    merged.shareLink = {
      ...base.shareLink,
      kind: merged.kind,
      target: merged.target,
      expiryDays: merged.expiryDays,
      status: merged.status,
      expiresAt: merged.expiresAt,
    };
  }
  return merged;
}

function funnelReady(overrides: Partial<FunnelStatus> = {}): FunnelStatus {
  return {
    state: "ready",
    funnelPort: 10000,
    linkPort: 41234,
    command: "tailscale funnel --bg --https=10000 http://127.0.0.1:41234",
    mounted: false,
    ...overrides,
  };
}

function folder(overrides: Partial<SharedFolder> = {}): SharedFolder {
  return {
    sharedFolderId: "documents",
    name: "Documents",
    path: "/home/user/Documents",
    available: true,
    ...overrides,
  };
}

const baseHandlers: Record<string, Handler> = {
  bootstrap: () => bootstrap(),
};

beforeEach(() => {
  mockedInvoke.mockReset();
});

describe("first-run onboarding", () => {
  it("starts on Welcome on a clean launch", async () => {
    mockInvoke(baseHandlers);
    render(<App />);
    expect(
      await screen.findByRole("heading", {
        level: 1,
        name: "Your folders, on your other devices.",
      }),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Get started" })).toBeEnabled();
  });

  it("shows Tailscale is required when Tailscale is missing and reports a failed Recheck", async () => {
    const user = userEvent.setup();
    const recheck = deferred<{ available: boolean; state: string }>();
    let checkCount = 0;
    mockInvoke({
      bootstrap: () => bootstrap(),
      check_tailscale: () => {
        checkCount += 1;
        if (checkCount === 1) {
          return { available: false, state: "missing" };
        }
        return recheck.promise;
      },
      open_external: () => undefined,
    });
    render(<App />);
    await user.click(await screen.findByRole("button", { name: "Get started" }));

    expect(
      await screen.findByRole("heading", {
        level: 1,
        name: "Tailscale is required",
      }),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "TailCloud uses your Tailnet to reach your other devices. Install Tailscale and sign in, then check again.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.queryByText(/Tailscale isn't running/),
    ).not.toBeInTheDocument();

    await user.click(
      screen.getByRole("button", { name: "Open tailscale.com/download" }),
    );
    expect(callsTo("open_external").at(-1)?.[1]).toEqual({
      url: TAILSCALE_DOWNLOAD_URL,
    });

    await user.click(screen.getByRole("button", { name: "Recheck" }));
    expect(await screen.findByText("Checking Tailscale…")).toBeInTheDocument();
    recheck.resolve({ available: false, state: "missing" });
    expect(
      await screen.findByText("Tailscale is still not available."),
    ).toBeInTheDocument();
  });

  it("shows the stopped-daemon note when Tailscale is not running, and proceeds to Attach when Recheck succeeds", async () => {
    const user = userEvent.setup();
    let check = 0;
    mockInvoke({
      bootstrap: () => bootstrap(),
      check_tailscale: () => {
        check += 1;
        return check === 1
          ? { available: false, state: "not_running" }
          : { available: true, state: "connected" };
      },
    });
    render(<App />);
    await user.click(await screen.findByRole("button", { name: "Get started" }));
    expect(
      await screen.findByText(
        "Tailscale isn't running. Start Tailscale, then check again.",
      ),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Recheck" }));
    expect(
      await screen.findByRole("heading", { level: 1, name: "Attach a folder" }),
    ).toBeInTheDocument();
  });

  it("shows the policy step with the exact snippet, blocks attaching, and shows the old-version message", async () => {
    const user = userEvent.setup();
    const policyRequired = {
      state: "policy_required" as const,
      version: "1.104.7",
      versionSupported: true,
      missingAttrs: ["drive:share"],
    };
    let readinessCount = 0;
    mockInvoke({
      bootstrap: () => bootstrap(),
      check_tailscale: () => ({ available: true, state: "connected" }),
      check_readiness: () => {
        readinessCount += 1;
        return readinessCount >= 3 ? ready : policyRequired;
      },
      copy_text: () => undefined,
      open_external: () => undefined,
    });
    render(<App />);
    await user.click(await screen.findByRole("button", { name: "Get started" }));
    expect(
      await screen.findByRole("heading", { level: 1, name: "Attach a folder" }),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Choose a folder on this computer. It becomes a Shared Folder on your Tailnet — its files stay where they are.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Share names use lowercase letters, _, spaces and (). Other characters become _.",
      ),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Choose folder…" }));
    expect(
      await screen.findByRole("heading", {
        level: 1,
        name: "One Tailnet policy change is needed",
      }),
    ).toBeInTheDocument();
    expect(screen.getByLabelText("Tailnet policy snippet").textContent).toBe(
      POLICY_SNIPPET,
    );
    expect(
      screen.getByText("Waiting for Taildrive attributes on this device…"),
    ).toBeInTheDocument();
    expect(callsTo("choose_folder")).toHaveLength(0);
    expect(callsTo("attach_folder")).toHaveLength(0);

    await user.click(screen.getByRole("button", { name: "Copy snippet" }));
    expect(callsTo("copy_text").at(-1)?.[1]).toEqual({ text: POLICY_SNIPPET });

    await user.click(
      screen.getByRole("button", { name: "Open admin policy page" }),
    );
    expect(callsTo("open_external").at(-1)?.[1]).toEqual({
      url: ADMIN_POLICY_URL,
    });

    await user.click(screen.getByRole("button", { name: "Recheck" }));
    expect(
      await screen.findByText(
        "Taildrive policy attributes aren't active yet. Save the policy and recheck.",
      ),
    ).toBeInTheDocument();
    expect(callsTo("choose_folder")).toHaveLength(0);

    // Recheck succeeds once the policy is active and unblocks attaching.
    await user.click(screen.getByRole("button", { name: "Recheck" }));
    expect(
      await screen.findByRole("heading", { level: 1, name: "Attach a folder" }),
    ).toBeInTheDocument();
  });

  it("shows the Tailscale version requirement when Tailscale is older than 1.64", async () => {
    const user = userEvent.setup();
    mockInvoke({
      bootstrap: () => bootstrap(),
      check_tailscale: () => ({ available: true, state: "connected" }),
      check_readiness: () => ({
        state: "policy_required",
        version: "1.63.9",
        versionSupported: false,
        missingAttrs: [],
      }),
    });
    render(<App />);
    await user.click(await screen.findByRole("button", { name: "Get started" }));
    await user.click(
      await screen.findByRole("button", { name: "Choose folder…" }),
    );
    expect(
      await screen.findByText(
        "Tailscale 1.64 or newer is required (found 1.63.9). Update Tailscale, then recheck.",
      ),
    ).toBeInTheDocument();
  });

  it("attaches a folder with the native picker and shows it on Home, or reports failure", async () => {
    const user = userEvent.setup();
    const attachDeferred = deferred<SharedFolder>();
    mockInvoke({
      bootstrap: () => bootstrap(),
      check_tailscale: () => ({ available: true, state: "connected" }),
      check_readiness: () => ready,
      choose_folder: () => "/home/user/Documents",
      attach_folder: () => attachDeferred.promise,
    });
    render(<App />);
    await user.click(await screen.findByRole("button", { name: "Get started" }));
    await user.click(
      await screen.findByRole("button", { name: "Choose folder…" }),
    );

    expect(
      await screen.findByText("Creating the Taildrive share for Documents…"),
    ).toBeInTheDocument();
    expect(callsTo("attach_folder").at(-1)?.[1]).toEqual({
      path: "/home/user/Documents",
    });

    attachDeferred.resolve(folder());
    expect(
      await screen.findByRole("heading", { level: 1, name: "Home" }),
    ).toBeInTheDocument();
    const card = await screen.findByRole("article", { name: "Documents" });
    expect(within(card).getByText("Shared")).toBeInTheDocument();
    expect(within(card).getByText("/home/user/Documents")).toBeInTheDocument();
    expect(within(card).getByText("Taildrive: documents")).toBeInTheDocument();
    expect(within(card).getByText("No Share Links yet")).toBeInTheDocument();
    expect(
      within(card).queryByRole("button", { name: /create link/i }),
    ).not.toBeInTheDocument();
    expect(
      within(card).queryByRole("button", { name: /edit|revoke/i }),
    ).not.toBeInTheDocument();
  });

  it("shows the attach failure copy and stays on Attach when drive share fails", async () => {
    const user = userEvent.setup();
    mockInvoke({
      bootstrap: () => bootstrap(),
      check_tailscale: () => ({ available: true, state: "connected" }),
      check_readiness: () => ready,
      choose_folder: () => "/home/user/Documents",
      attach_folder: () => {
        throw { code: "share_failed", message: "denied" };
      },
    });
    render(<App />);
    await user.click(await screen.findByRole("button", { name: "Get started" }));
    await user.click(
      await screen.findByRole("button", { name: "Choose folder…" }),
    );
    expect(await screen.findByRole("alert")).toHaveTextContent(
      ATTACH_ERROR_COPY,
    );
    expect(
      screen.getByRole("heading", { level: 1, name: "Attach a folder" }),
    ).toBeInTheDocument();
  });

  it("Not now completes onboarding and shows the empty Home state", async () => {
    const user = userEvent.setup();
    mockInvoke({
      bootstrap: () => bootstrap(),
      check_tailscale: () => ({ available: true, state: "connected" }),
      complete_onboarding: () => undefined,
    });
    render(<App />);
    await user.click(await screen.findByRole("button", { name: "Get started" }));
    await user.click(await screen.findByRole("button", { name: "Not now" }));

    expect(
      await screen.findByText("No Shared Folders yet"),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Attach a folder to make it available to your Devices on this Tailnet.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText("No other TailCloud Devices found"),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "TailCloud finds Hosts automatically on your Tailnet. If none appear, check Tailscale ACLs or a firewall blocking port 47800.",
      ),
    ).toBeInTheDocument();
    expect(callsTo("complete_onboarding")).toHaveLength(1);
  });
});

describe("Home and Shared Folder removal", () => {
  it("lists a seeded Shared Folder, confirms removal with the brief dialog copy, and removes it", async () => {
    const user = userEvent.setup();
    const removeDeferred = deferred<void>();
    mockInvoke({
      bootstrap: () =>
        bootstrap({
          startScreen: "home",
          folders: [folder()],
          tailscaleAvailable: true,
        }),
      remove_folder: () => removeDeferred.promise,
    });
    render(<App />);
    const card = await screen.findByRole("article", { name: "Documents" });
    expect(within(card).getByText("Shared")).toBeInTheDocument();

    await user.click(within(card).getByRole("button", { name: "Remove" }));
    const dialog = await screen.findByRole("dialog");
    expect(
      within(dialog).getByRole("heading", { name: "Remove Documents?" }),
    ).toBeInTheDocument();
    expect(
      within(dialog).getByText(
        "This stops sharing the folder with your Tailnet and removes its Taildrive share. Files on this computer are not deleted. Active Share Links for this folder stop working.",
      ),
    ).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Cancel" })).toHaveFocus();

    await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(screen.getByRole("article", { name: "Documents" })).toBeInTheDocument();

    await user.click(
      within(screen.getByRole("article", { name: "Documents" })).getByRole(
        "button",
        { name: "Remove" },
      ),
    );
    await user.click(
      within(await screen.findByRole("dialog")).getByRole("button", {
        name: "Remove folder",
      }),
    );
    expect(
      await screen.findByText("Removing Taildrive share…"),
    ).toBeInTheDocument();
    expect(callsTo("remove_folder").at(-1)?.[1]).toEqual({ id: "documents" });

    removeDeferred.resolve();
    await waitFor(() => {
      expect(
        screen.queryByRole("article", { name: "Documents" }),
      ).not.toBeInTheDocument();
    });
    expect(screen.getByText("No Shared Folders yet")).toBeInTheDocument();
  });

  it("keeps the folder and shows the failure copy when unshare fails", async () => {
    const user = userEvent.setup();
    mockInvoke({
      bootstrap: () =>
        bootstrap({
          startScreen: "home",
          folders: [folder()],
          tailscaleAvailable: true,
        }),
      remove_folder: () => {
        throw { code: "unshare_failed", message: "denied" };
      },
    });
    render(<App />);
    await user.click(
      await screen.findByRole("button", { name: "Remove" }),
    );
    await user.click(
      within(screen.getByRole("dialog")).getByRole("button", {
        name: "Remove folder",
      }),
    );
    const dialog = screen.getByRole("dialog");
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      REMOVE_ERROR_COPY,
    );
    await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(screen.getByRole("article", { name: "Documents" })).toBeInTheDocument();
  });

  it("shows the Tailscale off banner on Home and its Recheck leads to the check screen", async () => {
    const user = userEvent.setup();
    mockInvoke({
      bootstrap: () =>
        bootstrap({
          startScreen: "home",
          folders: [folder()],
          tailscaleAvailable: false,
        }),
      check_tailscale: () => ({ available: false, state: "missing" }),
    });
    render(<App />);
    expect(
      await screen.findByText(
        "Tailscale is off. Start Tailscale to reach your Tailnet and create Share Links.",
      ),
    ).toBeInTheDocument();
    expect(screen.getAllByText("Tailscale off").length).toBeGreaterThan(0);
    await user.click(screen.getByRole("button", { name: "Recheck" }));
    expect(
      await screen.findByRole("heading", {
        level: 1,
        name: "Tailscale is required",
      }),
    ).toBeInTheDocument();
  });
});

describe("Settings, tray, and Quit warning seam", () => {
  const settingsHome = () =>
    bootstrap({
      startScreen: "home",
      folders: [folder()],
      tailscaleAvailable: true,
    });

  it("shows default-on settings and persists Launch at login toggling through the command boundary", async () => {
    const user = userEvent.setup();
    let launchSetting = true;
    mockInvoke({
      bootstrap: () => settingsHome(),
      set_launch_at_login: (args) => {
        launchSetting = Boolean(args?.enabled);
        return {
          launchAtLogin: launchSetting,
          alertsEnabled: true,
          autoUpdateEnabled: true,
        };
      },
      set_alerts_enabled: (args) => ({
        launchAtLogin: launchSetting,
        alertsEnabled: Boolean(args?.enabled),
        autoUpdateEnabled: true,
      }),
    });
    render(<App />);
    await screen.findByRole("heading", { name: "Home" });
    await user.click(screen.getByRole("button", { name: /Settings/ }));

    expect(
      await screen.findByRole("heading", { level: 1, name: "Settings" }),
    ).toBeInTheDocument();
    const launchSwitch = screen.getByRole("switch", {
      name: "Launch at login",
    });
    expect(launchSwitch).toHaveAttribute("aria-checked", "true");
    expect(screen.getByText("Keeps this Host reachable after you sign in.")).toBeInTheDocument();
    expect(
      screen.getByText(
        "Closing the window keeps TailCloud running in the tray/menu bar. Quit from the tray stops this Host.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "No accounts. No telemetry. Your files stay on this computer.",
      ),
    ).toBeInTheDocument();

    await user.click(launchSwitch);
    await waitFor(() =>
      expect(
        screen.getByRole("switch", { name: "Launch at login" }),
      ).toHaveAttribute("aria-checked", "false"),
    );
    expect(callsTo("set_launch_at_login").at(-1)?.[1]).toEqual({ enabled: false });

    const alertsSwitch = screen.getByRole("switch", { name: "Desktop alerts" });
    expect(alertsSwitch).toHaveAttribute("aria-checked", "true");
    await user.click(alertsSwitch);
    await waitFor(() =>
      expect(
        screen.getByRole("switch", { name: "Desktop alerts" }),
      ).toHaveAttribute("aria-checked", "false"),
    );
    expect(callsTo("set_alerts_enabled").at(-1)?.[1]).toEqual({ enabled: false });
  });

  it("quits normally with zero active links and shows the brief warning with a fixture of 2", async () => {
    const user = userEvent.setup();
    let warningFixture: { count: number; title: string; body: string } | null = {
      count: 2,
      title: "Quit TailCloud while 2 Share Links are active?",
      body: "Quitting takes these links offline immediately. Recipients see an error until you reopen TailCloud.",
    };
    mockInvoke({
      bootstrap: () => settingsHome(),
      request_quit: () => ({ warning: warningFixture }),
      confirm_quit: () => undefined,
    });
    render(<App />);
    await screen.findByRole("heading", { name: "Home" });
    await user.click(screen.getByRole("button", { name: /Settings/ }));
    await user.click(
      await screen.findByRole("button", { name: "Quit TailCloud" }),
    );

    const dialog = await screen.findByRole("dialog");
    expect(
      within(dialog).getByRole("heading", {
        name: "Quit TailCloud while 2 Share Links are active?",
      }),
    ).toBeInTheDocument();
    expect(
      within(dialog).getByText(
        "Quitting takes these links offline immediately. Recipients see an error until you reopen TailCloud.",
      ),
    ).toBeInTheDocument();
    expect(
      within(dialog).getByRole("button", { name: "Keep running in tray" }),
    ).toHaveFocus();

    await user.click(
      within(dialog).getByRole("button", { name: "Keep running in tray" }),
    );
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(callsTo("confirm_quit")).toHaveLength(0);

    // Zero active links: quit happens through request_quit without a warning dialog.
    warningFixture = null;
    await user.click(screen.getByRole("button", { name: "Quit TailCloud" }));
    await waitFor(() => expect(callsTo("request_quit")).toHaveLength(2));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();

    // Fixture again to exercise the destructive confirmation path.
    warningFixture = {
      count: 2,
      title: "Quit TailCloud while 2 Share Links are active?",
      body: "Quitting takes these links offline immediately. Recipients see an error until you reopen TailCloud.",
    };
    await user.click(screen.getByRole("button", { name: "Quit TailCloud" }));
    await user.click(
      within(await screen.findByRole("dialog")).getByRole("button", {
        name: "Quit anyway",
      }),
    );
    expect(callsTo("confirm_quit")).toHaveLength(1);
  });

  it("reverts a failed launch-at-login toggle and reports the error", async () => {
    const user = userEvent.setup();
    mockInvoke({
      bootstrap: () => settingsHome(),
      set_launch_at_login: () => {
        throw { code: "autostart_failed", message: "denied" };
      },
    });
    render(<App />);
    await screen.findByRole("heading", { name: "Home" });
    await user.click(screen.getByRole("button", { name: /Settings/ }));
    await user.click(
      await screen.findByRole("switch", { name: "Launch at login" }),
    );
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Couldn't update launch at login. Try again.",
    );
    expect(
      screen.getByRole("switch", { name: "Launch at login" }),
    ).toHaveAttribute("aria-checked", "true");
  });
});

describe("Auto-update settings, prompt and non-blocking notices", () => {
  const settingsHome = () =>
    bootstrap({
      startScreen: "home",
      folders: [folder()],
      tailscaleAvailable: true,
    });

  it("defaults automatic updates on, persists the toggle, and checks manually", async () => {
    const user = userEvent.setup();
    let autoUpdate = true;
    mockInvoke({
      bootstrap: () => settingsHome(),
      get_update_status: () => ({
        state: "idle",
        currentVersion: "0.1.0",
      }),
      set_auto_update_enabled: (args) => {
        autoUpdate = Boolean(args?.enabled);
        return {
          launchAtLogin: true,
          alertsEnabled: true,
          autoUpdateEnabled: autoUpdate,
        };
      },
      check_for_updates: () => ({
        state: "up_to_date",
        currentVersion: "0.1.0",
      }),
    });
    render(<App />);
    await screen.findByRole("heading", { name: "Home" });
    await user.click(screen.getByRole("button", { name: /Settings/ }));

    const autoSwitch = await screen.findByRole("switch", {
      name: "Automatic updates",
    });
    expect(autoSwitch).toHaveAttribute("aria-checked", "true");
    expect(
      screen.getByText(
        "Checks for updates at startup and periodically, downloads verified updates and asks before restarting.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText("Updates check automatically when TailCloud starts."),
    ).toBeInTheDocument();

    await user.click(autoSwitch);
    await waitFor(() =>
      expect(
        screen.getByRole("switch", { name: "Automatic updates" }),
      ).toHaveAttribute("aria-checked", "false"),
    );
    expect(callsTo("set_auto_update_enabled").at(-1)?.[1]).toEqual({
      enabled: false,
    });

    await user.click(
      screen.getByRole("button", { name: "Check for updates" }),
    );
    expect(
      await screen.findByText("TailCloud 0.1.0 is up to date."),
    ).toBeInTheDocument();
    expect(callsTo("check_for_updates")).toHaveLength(1);
  });

  it("prompts for restart when an update is ready, supports Later and retries restart errors", async () => {
    const user = userEvent.setup();
    const readyStatus = {
      state: "ready_to_restart" as const,
      currentVersion: "0.1.0",
      version: "1.2.3",
      notes: "Bug fixes and improvements.",
    };
    mockInvoke({
      bootstrap: () => settingsHome(),
      get_update_status: () => readyStatus,
      install_update: () => {
        throw {
          code: "update_install_failed",
          message: "Couldn't install the update. Try again.",
        };
      },
    });
    render(<App />);
    await screen.findByRole("heading", { name: "Home" });

    const dialog = await screen.findByRole("dialog");
    expect(
      within(dialog).getByRole("heading", {
        name: "Restart to update TailCloud",
      }),
    ).toBeInTheDocument();
    expect(
      within(dialog).getByText(
        "TailCloud 1.2.3 has been downloaded and verified. Restart to finish updating.",
      ),
    ).toBeInTheDocument();
    expect(
      within(dialog).getByText("Bug fixes and improvements."),
    ).toBeInTheDocument();

    await user.click(within(dialog).getByRole("button", { name: "Restart now" }));
    expect(
      await within(dialog).findByText("Couldn't install the update. Try again."),
    ).toBeInTheDocument();
    expect(callsTo("install_update")).toHaveLength(1);

    await user.click(within(dialog).getByRole("button", { name: "Later" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /Settings/ }));
    expect(
      await screen.findByText(
        "TailCloud 1.2.3 is ready. Restart to finish updating.",
      ),
    ).toBeInTheDocument();
    await user.click(
      screen.getByRole("button", { name: "Restart to update" }),
    );
    await waitFor(() => expect(callsTo("install_update")).toHaveLength(2));
  });

  it("shows a failed check as a non-blocking notice without blocking the app", async () => {
    const user = userEvent.setup();
    mockInvoke({
      bootstrap: () => settingsHome(),
      get_update_status: () => ({
        state: "idle",
        currentVersion: "0.1.0",
      }),
      check_for_updates: () => ({
        state: "error",
        currentVersion: "0.1.0",
        message: "Couldn't check for updates. Try again.",
      }),
    });
    render(<App />);
    await screen.findByRole("heading", { name: "Home" });
    await user.click(screen.getByRole("button", { name: /Settings/ }));
    await user.click(
      await screen.findByRole("button", { name: "Check for updates" }),
    );
    expect(
      await screen.findByText("Couldn't check for updates. Try again."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();

    // The app remains usable; navigating back to Home works.
    await user.click(screen.getByRole("button", { name: /Home/ }));
    expect(
      await screen.findByRole("heading", { level: 1, name: "Home" }),
    ).toBeInTheDocument();
  });
});

describe("Devices discovery, Other hosts, rail and port 47800 busy", () => {
  const seededHome = () =>
    bootstrap({
      startScreen: "home",
      folders: [folder()],
      tailscaleAvailable: true,
      hostService: "running",
    });

  it("lists discovered Hosts as Online/Offline with last seen and Refresh", async () => {
    const user = userEvent.setup();
    const now = Math.floor(Date.now() / 1000);
    const refreshDeferred = deferred<HostInfo[]>();
    let discoverCalls = 0;
    mockInvoke({
      bootstrap: () => seededHome(),
      discover_hosts: () => {
        discoverCalls += 1;
        if (discoverCalls === 2) return refreshDeferred.promise;
        if (discoverCalls >= 3) {
          return [
            hostInfo({ nodeId: "n-a", displayName: "Peer A", online: true }),
            hostInfo({
              nodeId: "n-c",
              displayName: "Peer C",
              magicDnsName: "peer-c.example.ts.net",
              online: false,
              lastSeen: now - 300,
            }),
          ];
        }
        return [];
      },
    });
    render(<App />);
    await screen.findByRole("heading", { name: "Home" });

    await user.click(screen.getByRole("button", { name: /Devices/ }));
    expect(
      await screen.findByText("Looking for Hosts on your Tailnet…"),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("heading", { level: 1, name: "Devices" }),
    ).toBeInTheDocument();

    refreshDeferred.resolve([
      hostInfo({ nodeId: "n-a", displayName: "Peer A", online: true }),
      hostInfo({
        nodeId: "n-b",
        displayName: "Peer B",
        magicDnsName: "peer-b.example.ts.net",
        online: false,
        lastSeen: now - 720,
      }),
    ]);
    expect(await screen.findByText("Peer A")).toBeInTheDocument();
    expect(screen.getByText("Hosts on your Tailnet")).toBeInTheDocument();
    expect(screen.getByText("2 FOUND")).toBeInTheDocument();
    const onlineRow = screen.getByRole("listitem", { name: /Peer A/ });
    expect(within(onlineRow).getByText("Online")).toBeInTheDocument();
    expect(within(onlineRow).getByRole("button", { name: "Open" })).toBeEnabled();
    const offlineRow = screen.getByRole("listitem", { name: /Peer B/ });
    expect(within(offlineRow).getByText("Offline")).toBeInTheDocument();
    expect(
      within(offlineRow).getByText("Offline · last seen 12 minutes ago"),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Browsing needs the Host reachable. Files are not cached offline.",
      ),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Refresh" }));
    expect(await screen.findByText("Peer C")).toBeInTheDocument();
    expect(discoverCalls).toBe(3);
  });

  it("shows the empty Devices state with the brief copy and Refresh", async () => {
    const user = userEvent.setup();
    mockInvoke({
      bootstrap: () => seededHome(),
      discover_hosts: () => [],
    });
    render(<App />);
    await screen.findByRole("heading", { name: "Home" });
    await user.click(screen.getByRole("button", { name: /Devices/ }));

    expect(await screen.findByText("No Hosts found")).toBeInTheDocument();
    expect(
      screen.getByText(
        "TailCloud finds Hosts automatically on your Tailnet. If none appear, check that Tailscale ACLs or a firewall aren't blocking port 47800.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Browsing needs the Host reachable. Files are not cached offline.",
      ),
    ).toBeInTheDocument();
    const refreshButtons = screen.getAllByRole("button", { name: "Refresh" });
    expect(refreshButtons.length).toBeGreaterThanOrEqual(1);
    await user.click(refreshButtons[refreshButtons.length - 1]);
    await waitFor(() =>
      expect(callsTo("discover_hosts").length).toBeGreaterThanOrEqual(3),
    );
  });

  it("shows discovered Hosts in Home's Other hosts section", async () => {
    mockInvoke({
      bootstrap: () => seededHome(),
      discover_hosts: () => [
        hostInfo({ nodeId: "n-a", displayName: "Peer A", online: true }),
      ],
    });
    render(<App />);
    expect(await screen.findByText("Peer A")).toBeInTheDocument();
    expect(screen.queryByText("No other TailCloud Devices found")).not.toBeInTheDocument();
    expect(screen.getByText("Other hosts")).toBeInTheDocument();
  });

  it("orders the rail by Host role: Shared Folders first, then Devices; Devices first when none", async () => {
    mockInvoke({ bootstrap: () => seededHome() });
    const first = render(<App />);
    await screen.findByRole("heading", { name: "Home" });
    const labelOrder = () =>
      screen
        .getAllByRole("button")
        .map((button) => button.textContent ?? "")
        .filter((text) => /Home|Shared folders|Devices|Settings/.test(text));
    const withFolders = labelOrder();
    expect(withFolders.findIndex((text) => text.includes("Home"))).toBeLessThan(
      withFolders.findIndex((text) => text.includes("Devices")),
    );
    first.unmount();

    mockInvoke({
      bootstrap: () =>
        bootstrap({
          startScreen: "home",
          folders: [],
          tailscaleAvailable: true,
          hostService: "stopped",
        }),
    });
    render(<App />);
    await screen.findByRole("heading", { name: "Home" });
    const withoutFolders = labelOrder();
    expect(
      withoutFolders.findIndex((text) => text.includes("Devices")),
    ).toBeLessThan(
      withoutFolders.findIndex((text) => text.includes("Shared folders")),
    );
  });

  it("shows the port-47800-busy blocking screen with exact copy and Recheck", async () => {
    const user = userEvent.setup();
    const firstRecheck = deferred<{ state: string }>();
    let ensureCalls = 0;
    mockInvoke({
      bootstrap: () =>
        bootstrap({
          startScreen: "home",
          folders: [folder()],
          tailscaleAvailable: true,
          hostService: "port_busy",
        }),
      ensure_host_service: () => {
        ensureCalls += 1;
        if (ensureCalls === 1) return firstRecheck.promise;
        return { state: "running" };
      },
    });
    render(<App />);
    expect(
      await screen.findByRole("heading", { level: 1, name: PORT_BUSY_TITLE }),
    ).toBeInTheDocument();
    expect(screen.getByText(PORT_BUSY_BODY)).toBeInTheDocument();
    expect(screen.getByText(PORT_BUSY_FOOT)).toBeInTheDocument();
    expect(
      screen.queryByRole("heading", { name: "Home" }),
    ).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Recheck" }));
    expect(await screen.findByText("Checking port 47800…")).toBeInTheDocument();
    firstRecheck.resolve({ state: "port_busy" });
    expect(
      await screen.findByText("Port 47800 is still in use."),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Recheck" }));
    expect(
      await screen.findByRole("heading", { level: 1, name: "Home" }),
    ).toBeInTheDocument();
    expect(ensureCalls).toBe(2);
  });

  it("routes to the port-busy screen when attaching a folder hits a busy port", async () => {
    const user = userEvent.setup();
    mockInvoke({
      bootstrap: () => bootstrap(),
      check_tailscale: () => ({ available: true, state: "connected" }),
      check_readiness: () => ready,
      choose_folder: () => "/home/user/Documents",
      attach_folder: () => folder(),
      ensure_host_service: () => ({ state: "port_busy" }),
    });
    render(<App />);
    await user.click(await screen.findByRole("button", { name: "Get started" }));
    await user.click(
      await screen.findByRole("button", { name: "Choose folder…" }),
    );
    expect(
      await screen.findByRole("heading", { level: 1, name: PORT_BUSY_TITLE }),
    ).toBeInTheDocument();
    expect(callsTo("attach_folder")).toHaveLength(1);
    expect(callsTo("ensure_host_service")).toHaveLength(1);
  });

  it("keeps the Host running when ensure_host_service reports a partial bind", async () => {
    const user = userEvent.setup();
    mockInvoke({
      bootstrap: () => bootstrap(),
      check_tailscale: () => ({ available: true, state: "connected" }),
      check_readiness: () => ready,
      choose_folder: () => "/home/user/Documents",
      attach_folder: () => folder(),
      ensure_host_service: () => ({
        state: "running",
        boundAddrs: ["100.111.215.101:47800"],
        skippedAddrs: [
          {
            addr: "[fd7a:115c:a1e0::bc3b:d766]:47800",
            error: "Cannot assign requested address (os error 10049)",
          },
        ],
      }),
    });
    render(<App />);
    await user.click(await screen.findByRole("button", { name: "Get started" }));
    await user.click(
      await screen.findByRole("button", { name: "Choose folder…" }),
    );
    expect(
      await screen.findByRole("heading", { level: 1, name: "Home" }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("heading", { level: 1, name: PORT_BUSY_TITLE }),
    ).not.toBeInTheDocument();
    expect(callsTo("ensure_host_service")).toHaveLength(1);
  });
});

describe("Host local Shared Folder view (#22)", () => {
  it("opens a Shared Folder from Home and lists its local contents and Links placeholder", async () => {
    const user = userEvent.setup();
    mockInvoke({
      bootstrap: () =>
        bootstrap({
          startScreen: "home",
          folders: [folder()],
          tailscaleAvailable: true,
          hostService: "running",
        }),
      list_host_folder: () => [
        fileEntry({ name: "Inbox", isDir: true, size: null, modified: "28 Dec, 09:14" }),
        fileEntry({ name: "Q3 report.pdf", size: 2516582, modified: "27 Dec, 16:42" }),
        fileEntry({ name: "notes.md", size: 14336, modified: "26 Dec, 11:08" }),
      ],
    });
    render(<App />);
    const card = await screen.findByRole("article", { name: "Documents" });
    await user.click(within(card).getByRole("button", { name: "Open" }));

    expect(
      await screen.findByRole("heading", { level: 1, name: "Documents" }),
    ).toBeInTheDocument();
    expect(callsTo("list_host_folder").at(-1)?.[1]).toEqual({ id: "documents" });
    expect(await screen.findByText("Inbox")).toBeInTheDocument();
    expect(screen.getByText("Q3 report.pdf")).toBeInTheDocument();
    expect(screen.getByText("2.4 MB")).toBeInTheDocument();
    expect(screen.getByText("14 KB")).toBeInTheDocument();
    expect(
      screen.getByText(/Shared directly from this computer\. Changes here happen on disk\./),
    ).toBeInTheDocument();
    expect(
      screen.getByText("/home/user/Documents", { exact: false }),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("tab", { name: /Links/ }));
    expect(await screen.findByText("No Share Links yet")).toBeInTheDocument();
    expect(
      screen.getByText(
        "Share a file or folder from the Contents tab to send it to someone outside your Tailnet.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText("Share Links only work while this Host is online."),
    ).toBeInTheDocument();
    expect(
      screen.getByText(/A link is active until it expires or you revoke it\./),
    ).toBeInTheDocument();
    expect(
      screen.queryByText("Q3 report.pdf"),
    ).not.toBeInTheDocument();

    await user.click(screen.getByRole("tab", { name: "Contents" }));
    expect(await screen.findByText("Q3 report.pdf")).toBeInTheDocument();
    expect(callsTo("list_host_folder")).toHaveLength(2);
  });

  it("shows an empty local folder state and the missing-share notice on Home", async () => {
    const user = userEvent.setup();
    mockInvoke({
      bootstrap: () =>
        bootstrap({
          startScreen: "home",
          folders: [folder({ available: false })],
          tailscaleAvailable: true,
        }),
      list_host_folder: () => [],
    });
    render(<App />);
    const card = await screen.findByRole("article", { name: "Documents" });
    expect(within(card).getByText("Unavailable")).toBeInTheDocument();
    expect(
      within(card).getByText(
        "This folder's Taildrive share is missing on the Host. It is not removed automatically.",
      ),
    ).toBeInTheDocument();

    await user.click(within(card).getByRole("button", { name: "Open" }));
    expect(
      await screen.findByRole("heading", { level: 1, name: "Documents" }),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "This folder's Taildrive share is missing on the Host. It is not removed automatically.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByText("This folder is empty")).toBeInTheDocument();
    expect(
      screen.getByText(
        "Add files on this computer, or upload them from a Client on your Tailnet.",
      ),
    ).toBeInTheDocument();
  });
});

describe("Client browsing over Taildrive (#22)", () => {
  const peerHost = () =>
    hostInfo({
      nodeId: "n-peer",
      displayName: "Peer Host",
      magicDnsName: "peer-host.example.ts.net",
      online: true,
    });

  const clientBootstrap = (overrides: Partial<Bootstrap> = {}) =>
    bootstrap({
      startScreen: "home",
      folders: [],
      tailscaleAvailable: true,
      hostService: "running",
      hosts: [peerHost()],
      ...overrides,
    });

  async function openPeerHost(user: ReturnType<typeof userEvent.setup>) {
    await user.click(
      await screen.findByRole("button", { name: /Devices/ }),
    );
    const row = await screen.findByRole("listitem", { name: "Peer Host" });
    await user.click(within(row).getByRole("button", { name: "Open" }));
  }

  it("lists Shared Folders on a Host, opens one, and browses nested folders with Up and crumbs", async () => {
    const user = userEvent.setup();
    const sharesDeferred = deferred<string[]>();
    mockInvoke({
      bootstrap: () => clientBootstrap(),
      discover_hosts: () => [peerHost()],
      client_list_shares: () => sharesDeferred.promise,
      client_list_folder: (args) => {
        const path = (args?.path as string[]) ?? [];
        if (path.length === 0) {
          return [
            fileEntry({ name: "Inbox", isDir: true, size: null, modified: "28 Dec, 09:14" }),
            fileEntry({ name: "notes.md", size: 14336, modified: "26 Dec, 11:08" }),
            fileEntry({ name: "Q3 report.pdf", size: 2516582, modified: "27 Dec, 16:42" }),
          ];
        }
        return [
          fileEntry({ name: "draft.txt", size: 5, modified: "28 Dec, 10:02" }),
        ];
      },
    });
    render(<App />);
    await openPeerHost(user);

    expect(
      await screen.findByRole("heading", { level: 1, name: "Peer Host" }),
    ).toBeInTheDocument();
    expect(screen.getByText("Loading Shared Folders…")).toBeInTheDocument();
    expect(callsTo("client_list_shares").at(-1)?.[1]).toEqual({
      host: "peer-host.example.ts.net",
    });

    sharesDeferred.resolve(["documents", "photos__2026_"]);
    expect(await screen.findByText("Documents")).toBeInTheDocument();
    expect(screen.getByText("Photos__2026_")).toBeInTheDocument();
    expect(screen.getByText("Taildrive share: documents")).toBeInTheDocument();
    expect(screen.getByText("2 ON THIS HOST")).toBeInTheDocument();

    const openButtons = screen.getAllByRole("button", { name: "Open" });
    await user.click(openButtons[0]);
    expect(
      await screen.findByRole("heading", { level: 1, name: "Documents" }),
    ).toBeInTheDocument();
    expect(callsTo("client_list_folder").at(-1)?.[1]).toEqual({
      host: "peer-host.example.ts.net",
      share: "documents",
      path: [],
    });
    expect(await screen.findByText("notes.md")).toBeInTheDocument();
    expect(screen.getByText("Q3 report.pdf")).toBeInTheDocument();
    expect(screen.getByText("14 KB")).toBeInTheDocument();
    expect(screen.getByText("2.4 MB")).toBeInTheDocument();
    expect(
      screen.getByText("Select one or more files to upload to this folder."),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Inbox" }));
    expect(await screen.findByText("draft.txt")).toBeInTheDocument();
    expect(callsTo("client_list_folder").at(-1)?.[1]).toEqual({
      host: "peer-host.example.ts.net",
      share: "documents",
      path: ["Inbox"],
    });
    expect(screen.getByText("5 B")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "↑ Up" }));
    expect(await screen.findByText("Q3 report.pdf")).toBeInTheDocument();
    expect(callsTo("client_list_folder").at(-1)?.[1]).toEqual({
      host: "peer-host.example.ts.net",
      share: "documents",
      path: [],
    });
  });

  it("shows loading, empty, and missing-share union states for Shared Folders", async () => {
    const user = userEvent.setup();
    let listSharesCalls = 0;
    mockInvoke({
      bootstrap: () => clientBootstrap(),
      discover_hosts: () => [peerHost()],
      client_list_shares: () => {
        listSharesCalls += 1;
        return listSharesCalls === 1 ? ["documents"] : [];
      },
      client_list_folder: () => [
        fileEntry({ name: "notes.md" }),
      ],
    });
    render(<App />);
    await openPeerHost(user);
    expect(await screen.findByText("Documents")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Refresh" }));
    expect(
      await screen.findByText(
        "This folder's Taildrive share is missing on the Host. It is not removed automatically.",
      ),
    ).toBeInTheDocument();
    expect(screen.getAllByText("Unavailable").length).toBeGreaterThan(0);
    expect(screen.getByText("Documents")).toBeInTheDocument();
    expect(screen.getByText("MISSING SHARE")).toBeInTheDocument();
    expect(
      screen.queryByText("This Host has no Shared Folders yet."),
    ).not.toBeInTheDocument();
  });

  it("shows the empty Host Shared Folders state", async () => {
    const user = userEvent.setup();
    mockInvoke({
      bootstrap: () => clientBootstrap(),
      discover_hosts: () => [peerHost()],
      client_list_shares: () => [],
    });
    render(<App />);
    await openPeerHost(user);
    expect(
      await screen.findByText("This Host has no Shared Folders yet."),
    ).toBeInTheDocument();
  });

  it("shows Taildrive unreachable with Retry and recovers without any fallback", async () => {
    const user = userEvent.setup();
    let shareCalls = 0;
    mockInvoke({
      bootstrap: () => clientBootstrap(),
      discover_hosts: () => [peerHost()],
      client_list_shares: () => {
        shareCalls += 1;
        if (shareCalls === 1) {
          throw { code: "unreachable", message: "connection refused" };
        }
        return ["documents"];
      },
      client_list_folder: () => [],
    });
    render(<App />);
    await openPeerHost(user);

    expect(
      await screen.findByText("Taildrive is unreachable"),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "TailCloud couldn't reach Taildrive on this Device. No fallback transport is used.",
      ),
    ).toBeInTheDocument();
    expect(callsTo("client_list_folder")).toHaveLength(0);
    expect(
      screen.getByText("Shared folders can't be loaded"),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Retry" }));
    expect(await screen.findByText("Documents")).toBeInTheDocument();
    expect(shareCalls).toBe(2);
  });

  it("shows the access-denied panel with policy hint, Retry, copy and admin actions", async () => {
    const user = userEvent.setup();
    let shareCalls = 0;
    mockInvoke({
      bootstrap: () => clientBootstrap(),
      discover_hosts: () => [peerHost()],
      client_list_shares: () => {
        shareCalls += 1;
        throw { code: "access_denied", message: "403" };
      },
      copy_text: () => undefined,
      open_external: () => undefined,
    });
    render(<App />);
    await openPeerHost(user);

    const deniedAlert = await screen.findByRole("alert");
    expect(deniedAlert).toHaveTextContent(
      "Not permitted to read this Host's Shared Folders",
    );
    expect(deniedAlert).toHaveTextContent(
      "This Device is not permitted to read the Host's Shared Folders. The Host Owner needs to add the member-only Tailnet policy grant shown in the Host's setup step, then save the policy.",
    );
    expect(screen.getByText("Policy grant required")).toBeInTheDocument();
    const policyNote = screen.getByText((_content, element) => {
      return (
        element?.tagName === "P" &&
        element.textContent ===
          "This is a permission decision, not an empty folder and not a temporary connection problem. Ask the Host Owner to merge the member-only nodeAttrs and grants entries from the Host's guided setup step into the Tailnet policy file."
      );
    });
    expect(policyNote).toBeInTheDocument();
    expect(
      screen.queryByText("This Host has no Shared Folders yet."),
    ).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Retry" }));
    await waitFor(() => expect(shareCalls).toBe(2));
    expect(
      await screen.findByText("Not permitted to read this Host's Shared Folders"),
    ).toBeInTheDocument();

    await user.click(
      screen.getByRole("button", { name: /View policy snippet/ }),
    );
    expect(screen.getByLabelText("Tailnet policy snippet").textContent).toBe(
      POLICY_SNIPPET,
    );
    await user.click(screen.getByRole("button", { name: "Copy snippet" }));
    expect(callsTo("copy_text").at(-1)?.[1]).toEqual({ text: POLICY_SNIPPET });
    await user.click(
      screen.getByRole("button", { name: "Open admin policy page" }),
    );
    expect(callsTo("open_external").at(-1)?.[1]).toEqual({
      url: ADMIN_POLICY_URL,
    });

    await user.click(
      screen.getByRole("button", { name: "← Back to Devices" }),
    );
    expect(
      await screen.findByRole("heading", { level: 1, name: "Devices" }),
    ).toBeInTheDocument();
  });

  it("shows the Host offline no-cache state for an offline Host and Retry re-discovers", async () => {
    const user = userEvent.setup();
    const now = Math.floor(Date.now() / 1000);
    const offlineHost = hostInfo({
      nodeId: "n-offline",
      displayName: "dell-desktop",
      magicDnsName: "dell-desktop.example.ts.net",
      online: false,
      lastSeen: now - 720,
    });
    mockInvoke({
      bootstrap: () => clientBootstrap({ hosts: [offlineHost] }),
      discover_hosts: () => [offlineHost],
    });
    render(<App />);
    await user.click(
      await screen.findByRole("button", { name: /Devices/ }),
    );
    const row = await screen.findByRole("listitem", { name: "dell-desktop" });
    await user.click(within(row).getByRole("button", { name: "Open" }));

    expect(
      await screen.findByText("dell-desktop is offline"),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Last seen 12 minutes ago. Files aren't cached offline, so its Shared Folders can't be browsed right now.",
      ),
    ).toBeInTheDocument();
    expect(callsTo("client_list_shares")).toHaveLength(0);

    const before = callsTo("discover_hosts").length;
    await user.click(screen.getByRole("button", { name: "Retry" }));
    await waitFor(() =>
      expect(callsTo("discover_hosts").length).toBeGreaterThan(before),
    );
    expect(
      await screen.findByText("dell-desktop is offline"),
    ).toBeInTheDocument();
  });

  it("shows Tailscale off on Client Devices with download only when missing, then recovers on Recheck", async () => {
    const user = userEvent.setup();
    mockInvoke({
      bootstrap: () =>
        bootstrap({
          startScreen: "home",
          folders: [],
          tailscaleAvailable: false,
          tailscaleState: "missing",
        }),
      discover_hosts: () => [],
      check_tailscale: () => ({ available: true, state: "connected" }),
      ensure_host_service: () => ({ state: "stopped" }),
      open_external: () => undefined,
    });
    render(<App />);
    await user.click(
      await screen.findByRole("button", { name: /Devices/ }),
    );
    expect(
      await screen.findByText("Devices unavailable"),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Start Tailscale to discover Hosts and reach their Shared Folders.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Tailscale is off. Start Tailscale to reach your Tailnet and create Share Links.",
      ),
    ).toBeInTheDocument();
    const downloadButton = screen.getByRole("button", {
      name: "Open tailscale.com/download",
    });
    await user.click(downloadButton);
    expect(callsTo("open_external").at(-1)?.[1]).toEqual({
      url: TAILSCALE_DOWNLOAD_URL,
    });

    const recheckButtons = screen.getAllByRole("button", { name: "Recheck" });
    await user.click(recheckButtons[recheckButtons.length - 1]);
    expect(await screen.findByText("No Hosts found")).toBeInTheDocument();
    expect(screen.queryByText("Devices unavailable")).not.toBeInTheDocument();
  });
});

describe("Client file browser actions and dialogs (#22)", () => {
  const peerHost = () =>
    hostInfo({
      nodeId: "n-peer",
      displayName: "Peer Host",
      magicDnsName: "peer-host.example.ts.net",
      online: true,
    });

  function mockClient(
    handlers: Record<string, Handler>,
    entries = [fileEntry({ name: "notes.md" })],
  ) {
    mockInvoke({
      bootstrap: () =>
        bootstrap({
          startScreen: "home",
          folders: [],
          tailscaleAvailable: true,
          hostService: "running",
          hosts: [peerHost()],
        }),
      discover_hosts: () => [peerHost()],
      client_list_shares: () => ["documents"],
      client_list_folder: () => entries,
      ...handlers,
    });
  }

  async function openFolder(user: ReturnType<typeof userEvent.setup>) {
    await user.click(
      await screen.findByRole("button", { name: /Devices/ }),
    );
    const row = await screen.findByRole("listitem", { name: "Peer Host" });
    await user.click(within(row).getByRole("button", { name: "Open" }));
    const openShare = await screen.findByRole("button", { name: "Open" });
    await user.click(openShare);
    await screen.findByText("notes.md");
  }

  it("shows the row menu copy and downloads via the OS default app command", async () => {
    const user = userEvent.setup();
    mockClient({
      client_download_file: () => undefined,
      client_list_folder: () => [
        fileEntry({ name: "Inbox", isDir: true, size: null, modified: "28 Dec, 09:14" }),
        fileEntry({ name: "notes.md" }),
      ],
    });
    render(<App />);
    await openFolder(user);

    expect(
      screen.getByText("Select one or more files to upload to this folder."),
    ).toBeInTheDocument();
    await user.click(
      screen.getByRole("button", { name: "Actions for notes.md" }),
    );
    expect(
      screen.getByRole("menuitem", { name: "Download / Open" }),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Opens with your system's default app. No in-app preview or editing.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("menuitem", { name: "Rename" })).toBeInTheDocument();
    expect(screen.getByRole("menuitem", { name: "Delete" })).toBeInTheDocument();

    await user.click(
      screen.getByRole("menuitem", { name: "Download / Open" }),
    );
    expect(callsTo("client_download_file").at(-1)?.[1]).toEqual({
      host: "peer-host.example.ts.net",
      share: "documents",
      path: [],
      name: "notes.md",
    });

    await user.click(
      screen.getByRole("button", { name: "Actions for Inbox" }),
    );
    expect(
      screen.getByRole("menuitem", { name: "Download / Open" }),
    ).toBeDisabled();
  });

  it("shows a distinct open-failure message when the downloaded file cannot be opened", async () => {
    const user = userEvent.setup();
    mockClient({
      client_list_folder: () => [
        fileEntry({ name: "Inbox", isDir: true, size: null, modified: "28 Dec, 09:14" }),
        fileEntry({ name: "notes.md" }),
      ],
      client_download_file: () => {
        throw { code: "open_failed", message: "No app can open this file." };
      },
    });
    render(<App />);
    await openFolder(user);

    await user.click(
      screen.getByRole("button", { name: "Actions for notes.md" }),
    );
    await user.click(
      screen.getByRole("menuitem", { name: "Download / Open" }),
    );
    expect(
      await screen.findByText("Downloaded notes.md, but couldn't open it."),
    ).toBeInTheDocument();
    expect(
      screen.queryByText("Couldn't download notes.md. Try again."),
    ).not.toBeInTheDocument();
  });

  it("keeps the download-failure message for a download error", async () => {
    const user = userEvent.setup();
    mockClient({
      client_list_folder: () => [
        fileEntry({ name: "Inbox", isDir: true, size: null, modified: "28 Dec, 09:14" }),
        fileEntry({ name: "notes.md" }),
      ],
      client_download_file: () => {
        throw { code: "io_error", message: "disk full" };
      },
    });
    render(<App />);
    await openFolder(user);

    await user.click(
      screen.getByRole("button", { name: "Actions for notes.md" }),
    );
    await user.click(
      screen.getByRole("menuitem", { name: "Download / Open" }),
    );
    expect(
      await screen.findByText("Couldn't download notes.md. Try again."),
    ).toBeInTheDocument();
    expect(
      screen.queryByText("Downloaded notes.md, but couldn't open it."),
    ).not.toBeInTheDocument();
  });

  it("uploads multiple selected files, shows progress, and reports failed files", async () => {
    const user = userEvent.setup();
    const firstUpload = deferred<void>();
    let uploadCalls = 0;
    mockClient({
      pick_upload_files: () => ["/tmp/a.txt", "/tmp/b.txt"],
      client_upload_file: () => {
        uploadCalls += 1;
        if (uploadCalls === 1) return firstUpload.promise;
        throw { code: "io_error", message: "failed" };
      },
    });
    render(<App />);
    await openFolder(user);

    await user.click(screen.getByRole("button", { name: "Upload" }));
    expect(
      await screen.findByText("Uploading a.txt (1 of 2)…"),
    ).toBeInTheDocument();
    expect(callsTo("pick_upload_files")).toHaveLength(1);
    expect(callsTo("client_upload_file").at(-1)?.[1]).toEqual({
      host: "peer-host.example.ts.net",
      share: "documents",
      path: [],
      localPath: "/tmp/a.txt",
    });

    firstUpload.resolve();
    expect(
      await screen.findByText("Couldn't upload b.txt. Try again."),
    ).toBeInTheDocument();
    expect(callsTo("client_upload_file")).toHaveLength(2);
    expect(callsTo("client_upload_file").at(-1)?.[1]).toEqual({
      host: "peer-host.example.ts.net",
      share: "documents",
      path: [],
      localPath: "/tmp/b.txt",
    });
    expect(callsTo("client_list_folder").length).toBeGreaterThanOrEqual(2);
  });

  it("creates a folder from the New folder dialog after validating the name", async () => {
    const user = userEvent.setup();
    mockClient({
      client_create_folder: () => undefined,
    });
    render(<App />);
    await openFolder(user);

    await user.click(screen.getByRole("button", { name: "New folder" }));
    const dialog = await screen.findByRole("dialog");
    expect(
      within(dialog).getByRole("heading", { name: "New folder" }),
    ).toBeInTheDocument();
    expect(
      within(dialog).getByText("Create a folder inside Documents on Peer Host."),
    ).toBeInTheDocument();
    const createButton = within(dialog).getByRole("button", { name: "Create" });
    expect(createButton).toBeDisabled();

    const input = within(dialog).getByLabelText("Folder name");
    await user.type(input, "a/b");
    expect(
      within(dialog).getByText(/Names can't contain \/ or \\/),
    ).toBeInTheDocument();
    expect(createButton).toBeDisabled();

    await user.clear(input);
    await user.type(input, "Reports");
    expect(createButton).toBeEnabled();
    await user.click(createButton);

    expect(callsTo("client_create_folder").at(-1)?.[1]).toEqual({
      host: "peer-host.example.ts.net",
      share: "documents",
      path: [],
      name: "Reports",
    });
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    expect(callsTo("client_list_folder").length).toBeGreaterThanOrEqual(2);
  });

  it("renames an item through the dialog and keeps the dialog open on conflict", async () => {
    const user = userEvent.setup();
    let renameCalls = 0;
    mockClient({
      client_rename_item: () => {
        renameCalls += 1;
        if (renameCalls === 1) {
          throw { code: "conflict", message: "412" };
        }
        return undefined;
      },
    });
    render(<App />);
    await openFolder(user);

    await user.click(
      screen.getByRole("button", { name: "Actions for notes.md" }),
    );
    await user.click(screen.getByRole("menuitem", { name: "Rename" }));
    const dialog = await screen.findByRole("dialog");
    expect(
      within(dialog).getByRole("heading", { name: "Rename notes.md" }),
    ).toBeInTheDocument();
    expect(
      within(dialog).getByText(
        "The file keeps its contents and stays in Documents.",
      ),
    ).toBeInTheDocument();
    const saveButton = within(dialog).getByRole("button", { name: "Save" });
    expect(saveButton).toBeDisabled();

    const input = within(dialog).getByLabelText("New name");
    expect(input).toHaveValue("notes.md");
    await user.clear(input);
    await user.type(input, "notes-v2.md");
    expect(saveButton).toBeEnabled();
    await user.click(saveButton);

    expect(
      await within(dialog).findByText(
        "An item with that name already exists here.",
      ),
    ).toBeInTheDocument();
    expect(callsTo("client_rename_item").at(-1)?.[1]).toEqual({
      host: "peer-host.example.ts.net",
      share: "documents",
      path: [],
      oldName: "notes.md",
      newName: "notes-v2.md",
    });

    await user.click(saveButton);
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    expect(renameCalls).toBe(2);
    expect(callsTo("client_list_folder").length).toBeGreaterThanOrEqual(2);
  });

  it("deletes an item only after the destructive confirmation dialog", async () => {
    const user = userEvent.setup();
    mockClient({
      client_delete_item: () => undefined,
    });
    render(<App />);
    await openFolder(user);

    await user.click(
      screen.getByRole("button", { name: "Actions for notes.md" }),
    );
    await user.click(screen.getByRole("menuitem", { name: "Delete" }));
    let dialog = await screen.findByRole("dialog");
    expect(
      within(dialog).getByRole("heading", { name: "Delete notes.md?" }),
    ).toBeInTheDocument();
    expect(
      within(dialog).getByText(
        "This permanently deletes the item from the Shared Folder. There is no trash or undo.",
      ),
    ).toBeInTheDocument();
    expect(
      within(dialog).getByRole("button", { name: "Cancel" }),
    ).toHaveFocus();
    await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(callsTo("client_delete_item")).toHaveLength(0);

    await user.click(
      screen.getByRole("button", { name: "Actions for notes.md" }),
    );
    await user.click(screen.getByRole("menuitem", { name: "Delete" }));
    dialog = await screen.findByRole("dialog");
    await user.click(within(dialog).getByRole("button", { name: "Delete" }));
    expect(callsTo("client_delete_item").at(-1)?.[1]).toEqual({
      host: "peer-host.example.ts.net",
      share: "documents",
      path: [],
      name: "notes.md",
    });
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    expect(callsTo("client_list_folder").length).toBeGreaterThanOrEqual(2);
  });

  it("shows the missing-share panel for not_found and returns to the Host", async () => {
    const user = userEvent.setup();
    mockClient(
      {
        client_list_folder: () => {
          throw { code: "not_found", message: "404" };
        },
      },
      [],
    );
    render(<App />);
    await user.click(
      await screen.findByRole("button", { name: /Devices/ }),
    );
    const row = await screen.findByRole("listitem", { name: "Peer Host" });
    await user.click(within(row).getByRole("button", { name: "Open" }));
    await user.click(await screen.findByRole("button", { name: "Open" }));

    expect(
      await screen.findByText(
        "This folder's Taildrive share is missing on the Host. It is not removed automatically.",
      ),
    ).toBeInTheDocument();
    await user.click(
      screen.getByRole("button", { name: "← Back to Peer Host" }),
    );
    expect(
      await screen.findByRole("heading", { level: 1, name: "Peer Host" }),
    ).toBeInTheDocument();
    expect(await screen.findByText("Documents")).toBeInTheDocument();
  });

  it("shows the empty folder state with Upload and New folder actions", async () => {
    const user = userEvent.setup();
    mockClient({}, []);
    render(<App />);
    await user.click(
      await screen.findByRole("button", { name: /Devices/ }),
    );
    const row = await screen.findByRole("listitem", { name: "Peer Host" });
    await user.click(within(row).getByRole("button", { name: "Open" }));
    await user.click(await screen.findByRole("button", { name: "Open" }));

    expect(await screen.findByText("This folder is empty")).toBeInTheDocument();
    expect(
      screen.getByText("Upload files or create a folder."),
    ).toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: "Upload" }).length).toBeGreaterThanOrEqual(2);
    expect(screen.getAllByRole("button", { name: "New folder" }).length).toBeGreaterThanOrEqual(2);
  });
});

describe("Download Links: Share sheet, Links tab and Funnel step (#23)", () => {
  const nowSecs = () => Math.floor(Date.now() / 1000);

  async function openFolderForSharing(
    user: ReturnType<typeof userEvent.setup>,
    handlers: Record<string, Handler> = {},
  ) {
    mockInvoke({
      bootstrap: () =>
        bootstrap({
          startScreen: "home",
          folders: [folder()],
          tailscaleAvailable: true,
          hostService: "running",
        }),
      list_host_folder: () => [
        fileEntry({
          name: "Inbox",
          isDir: true,
          size: null,
          modified: "28 Dec, 09:14",
        }),
        fileEntry({
          name: "Q3 report.pdf",
          size: 2516582,
          modified: "27 Dec, 16:42",
        }),
      ],
      list_share_links: () => [],
      ...handlers,
    });
    render(<App />);
    const card = await screen.findByRole("article", { name: "Documents" });
    await user.click(within(card).getByRole("button", { name: "Open" }));
    await screen.findByRole("heading", { level: 1, name: "Documents" });
    await screen.findByText("Q3 report.pdf");
  }

  async function openShareChoice(
    user: ReturnType<typeof userEvent.setup>,
    handlers: Record<string, Handler> = {},
  ) {
    await openFolderForSharing(user, handlers);
    const row = screen.getByText("Q3 report.pdf").closest("tr");
    expect(row).not.toBeNull();
    await user.click(
      within(row as HTMLElement).getByRole("button", { name: "Share" }),
    );
    return screen.findByRole("dialog");
  }

  it("opens the Share choice and the Download Link form with default 7 days and an optional password", async () => {
    const user = userEvent.setup();
    let funnelCalls = 0;
    const choice = await openShareChoice(user, {
      get_funnel_status: () => {
        funnelCalls += 1;
        return funnelReady();
      },
    });

    expect(
      within(choice).getByRole("heading", { name: "Share Q3 report.pdf" }),
    ).toBeInTheDocument();
    expect(
      within(choice).getByText(
        "Choose what people outside your Tailnet can do with this item.",
      ),
    ).toBeInTheDocument();
    expect(
      within(choice).getByText(
        "Recipients can download this file or folder.",
      ),
    ).toBeInTheDocument();
    expect(
      within(choice).getByText(
        "Recipients can upload files into a folder without seeing its contents.",
      ),
    ).toBeInTheDocument();
    expect(
      within(choice).getByRole("button", { name: "Drop Link" }),
    ).toBeDisabled();
    expect(
      within(choice).getByText(
        "Request a link is available to Clients in TailCloud when the Host Owner enables Link Requests for a Shared Folder.",
      ),
    ).toBeInTheDocument();
    expect(within(choice).queryByText(/Later · #27/)).not.toBeInTheDocument();

    await user.click(
      within(choice).getByRole("button", { name: "Download Link" }),
    );
    expect(funnelCalls).toBe(1);
    const form = await screen.findByRole("dialog");
    expect(
      within(form).getByRole("heading", { name: "Create a Download Link" }),
    ).toBeInTheDocument();
    expect(
      within(form).getByText("Target: Q3 report.pdf · Documents"),
    ).toBeInTheDocument();
    expect(within(form).getByLabelText("Label (optional)")).toHaveAttribute(
      "placeholder",
      "e.g. Q3 report for Alex",
    );
    expect(within(form).getByRole("radio", { name: "7 days" })).toBeChecked();
    expect(
      within(form).getByRole("radio", { name: "1 day" }),
    ).not.toBeChecked();
    expect(
      within(form).getByRole("radio", { name: "30 days" }),
    ).toBeInTheDocument();
    expect(
      within(form).getByRole("radio", { name: "Never" }),
    ).toBeInTheDocument();
    const passwordInput = within(form).getByLabelText("Password (optional)");
    expect(passwordInput).toHaveAttribute("type", "password");
    expect(passwordInput).toHaveValue("");
    expect(passwordInput).toHaveAttribute("placeholder", "Leave blank for no password");
    expect(passwordInput).toHaveAttribute("autocomplete", "new-password");
    expect(
      within(form).getByText("This link only works while this Host is online."),
    ).toBeInTheDocument();
    expect(
      within(form).getByText(
        /If TailCloud or this computer goes offline, recipients see an error — files are not queued or relayed\./,
      ),
    ).toBeInTheDocument();

    await user.click(within(form).getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("creates a Download Link, shows the created state, copies the URL and refreshes Links", async () => {
    const user = userEvent.setup();
    const createDeferred = deferred<ShareLink>();
    const created = shareLink({
      label: "Q3 report for Alex",
      expiryDays: 30,
      expiresAt: nowSecs() + 30 * 86_400,
      url: "https://host.example.ts.net:10000/s/created-token",
    });
    const choice = await openShareChoice(user, {
      get_funnel_status: () => funnelReady(),
      list_share_links: () => [],
      create_share_link: () => createDeferred.promise,
      copy_text: () => undefined,
    });
    await user.click(
      within(choice).getByRole("button", { name: "Download Link" }),
    );
    const form = await screen.findByRole("dialog");
    await user.type(
      within(form).getByLabelText("Label (optional)"),
      "Q3 report for Alex",
    );
    await user.click(within(form).getByRole("radio", { name: "30 days" }));
    await user.type(
      within(form).getByLabelText("Password (optional)"),
      "let me in",
    );
    await user.click(within(form).getByRole("button", { name: "Create link" }));

    expect(await screen.findByText("Creating Share Link…")).toBeInTheDocument();
    expect(callsTo("create_share_link").at(-1)?.[1]).toEqual({
      sharedFolderId: "documents",
      target: "Q3 report.pdf",
      label: "Q3 report for Alex",
      expiryDays: 30,
      password: "let me in",
    });

    createDeferred.resolve(created);
    expect(
      await screen.findByRole("heading", { name: "Share Link created" }),
    ).toBeInTheDocument();
    const urlInput = screen.getByLabelText("Link");
    expect(urlInput).toHaveValue(created.url);
    expect(urlInput).toHaveAttribute("readonly");
    expect(
      screen.getByText("This link only works while this Host is online."),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "It is active until it expires or you revoke it.",
        { exact: false },
      ),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Copy link" }));
    expect(callsTo("copy_text").at(-1)?.[1]).toEqual({ text: created.url });
    expect(await screen.findByText("Copied to clipboard")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Copied" })).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Done" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    await waitFor(() =>
      expect(callsTo("list_share_links").length).toBeGreaterThanOrEqual(2),
    );
  });

  it("shows the creation failure dialog and retries with the default expiry and no label", async () => {
    const user = userEvent.setup();
    let createCalls = 0;
    const choice = await openShareChoice(user, {
      get_funnel_status: () => funnelReady(),
      create_share_link: () => {
        createCalls += 1;
        if (createCalls === 1) {
          throw { code: "funnel_error", message: "mount failed" };
        }
        return shareLink({
          label: null,
          url: "https://host.example.ts.net:10000/s/retry-token",
        });
      },
    });
    await user.click(
      within(choice).getByRole("button", { name: "Download Link" }),
    );
    const form = await screen.findByRole("dialog");
    await user.click(within(form).getByRole("button", { name: "Create link" }));

    expect(
      await screen.findByRole("heading", {
        name: "Couldn't create the Share Link",
      }),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Check that Tailscale Funnel is enabled and a Funnel port is available, then try again.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText("No relay fallback and no automatic port switch."),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Try again" }));
    expect(
      await screen.findByRole("heading", { name: "Share Link created" }),
    ).toBeInTheDocument();
    expect(callsTo("create_share_link")).toHaveLength(2);
    expect(callsTo("create_share_link").at(-1)?.[1]).toEqual({
      sharedFolderId: "documents",
      target: "Q3 report.pdf",
      label: null,
      expiryDays: 7,
      password: null,
    });
  });

  it("shows a clear unsupported-platform message instead of the generic creation failure", async () => {
    const user = userEvent.setup();
    const choice = await openShareChoice(user, {
      get_funnel_status: () => funnelReady(),
      create_share_link: () => {
        throw {
          code: "unsupported_platform",
          message: "Public Share Links aren't supported on this platform.",
        };
      },
    });
    await user.click(
      within(choice).getByRole("button", { name: "Download Link" }),
    );
    const form = await screen.findByRole("dialog");
    await user.click(within(form).getByRole("button", { name: "Create link" }));

    expect(
      await screen.findByRole("heading", {
        name: "Public links aren't supported on this platform",
      }),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "TailCloud can create public Share Links only on Windows, macOS and Linux Hosts with Tailscale ServeConfig support.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.queryByText("Couldn't create the Share Link"),
    ).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Try again" })).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Close" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("shows the unsupported-platform message when Funnel status is unsupported", async () => {
    const user = userEvent.setup();
    const choice = await openShareChoice(user, {
      get_funnel_status: () => {
        throw {
          code: "unsupported_platform",
          message: "Public Share Links aren't supported on this platform.",
        };
      },
    });
    await user.click(
      within(choice).getByRole("button", { name: "Download Link" }),
    );

    expect(
      await screen.findByRole("heading", {
        name: "Public links aren't supported on this platform",
      }),
    ).toBeInTheDocument();
    expect(
      screen.queryByText("Couldn't create the Share Link"),
    ).not.toBeInTheDocument();
  });

  it("shows the guided Funnel approval step, checks, reports failure and proceeds when ready", async () => {
    const user = userEvent.setup();
    const approval: FunnelStatus = {
      state: "approval_required",
      funnelPort: 10000,
      linkPort: 41234,
      command: "tailscale funnel --bg --https=10000 http://127.0.0.1:41234",
      mounted: false,
    };
    let funnelCalls = 0;
    const recheckDeferred = deferred<FunnelStatus>();
    const choice = await openShareChoice(user, {
      get_funnel_status: () => {
        funnelCalls += 1;
        if (funnelCalls === 1) return approval;
        if (funnelCalls === 2) return recheckDeferred.promise;
        return funnelReady();
      },
      copy_text: () => undefined,
    });
    await user.click(
      within(choice).getByRole("button", { name: "Download Link" }),
    );

    expect(
      await screen.findByRole("heading", { name: "Enable public links once" }),
    ).toBeInTheDocument();
    expect(screen.getByText("Chosen Funnel port: 10000")).toBeInTheDocument();
    const commandText = screen.getByText(approval.command as string);
    expect(commandText).toBeInTheDocument();
    expect(commandText.textContent).not.toContain("reset");
    expect(commandText.textContent).toContain("--https=10000");
    expect(
      screen.getByText(/TailCloud supplies the chosen free Funnel port/),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Copy command" }));
    expect(callsTo("copy_text").at(-1)?.[1]).toEqual({ text: approval.command });
    expect(await screen.findByText("Copied to clipboard")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Recheck" }));
    expect(
      await screen.findByText("Checking Funnel access…"),
    ).toBeInTheDocument();
    recheckDeferred.resolve(approval);
    expect(
      await screen.findByText("Funnel isn't enabled for this Tailnet yet."),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Recheck" }));
    expect(
      await screen.findByRole("heading", { name: "Create a Download Link" }),
    ).toBeInTheDocument();
    expect(funnelCalls).toBe(3);
  });

  it("shows the all-Funnel-ports-taken state and Maybe later returns to the folder", async () => {
    const user = userEvent.setup();
    const choice = await openShareChoice(user, {
      get_funnel_status: () => ({
        state: "ports_taken",
        funnelPort: null,
        linkPort: 41234,
        command: null,
        mounted: false,
      }),
    });
    await user.click(
      within(choice).getByRole("button", { name: "Download Link" }),
    );

    expect(
      await screen.findByRole("heading", {
        name: "Public Share Links are unavailable",
      }),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Ports 443, 8443 and 10000 are in use by other services. Free one and recheck.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText(/TailCloud never touches Serve-private handlers/),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Recheck" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Maybe later" }));
    expect(
      screen.queryByRole("heading", {
        name: "Public Share Links are unavailable",
      }),
    ).not.toBeInTheDocument();
    expect(screen.getByText("Q3 report.pdf")).toBeInTheDocument();
  });

  it("blocks creating with the Host offline dialog and rechecks successfully", async () => {
    const user = userEvent.setup();
    let funnelCalls = 0;
    const choice = await openShareChoice(user, {
      get_funnel_status: () => {
        funnelCalls += 1;
        if (funnelCalls === 1) {
          throw { code: "tailscale_unavailable", message: "Tailscale is not running." };
        }
        return funnelReady();
      },
    });
    await user.click(
      within(choice).getByRole("button", { name: "Download Link" }),
    );
    expect(
      await screen.findByRole("heading", { name: "This Host is offline" }),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "A Share Link won't work until TailCloud and Tailscale are running on this Host. Recipients see a browser/Tailscale error or 502 — there is no queueing or relay fallback.",
      ),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Recheck" }));
    expect(
      await screen.findByRole("heading", { name: "Create a Download Link" }),
    ).toBeInTheDocument();
    expect(funnelCalls).toBe(2);
  });

  it("lists active, expired and revoked Share Links with copy, and confirms permanent revoke with failure handling", async () => {
    const user = userEvent.setup();
    const now = nowSecs();
    const active1 = shareLink({
      id: "lnk-1",
      label: "Q3 report for Alex",
      target: "Q3 report.pdf",
      targetKind: "file",
      expiresAt: now + 6 * 86_400 + 12 * 3600,
      url: "https://host.example.ts.net:10000/s/token-one",
    });
    const active2 = shareLink({
      id: "lnk-2",
      label: "Team handoff",
      target: "Inbox",
      targetKind: "folder",
      expiryDays: null,
      expiresAt: null,
      url: "https://host.example.ts.net:10000/s/token-two",
    });
    const expired = shareLink({
      id: "lnk-3",
      label: "Old handoff",
      target: "archive.zip",
      targetKind: "file",
      expiresAt: now - 3 * 86_400 - 12 * 3600,
      status: "expired",
      url: "https://host.example.ts.net:10000/s/token-three",
    });
    const revoked = shareLink({
      id: "lnk-4",
      label: "Revoked sample",
      target: "notes.md",
      targetKind: "file",
      expiresAt: now - 2 * 86_400 - 12 * 3600,
      revoked: true,
      status: "revoked",
      url: "https://host.example.ts.net:10000/s/token-four",
    });
    let linksResponse = [active1, active2, expired, revoked];
    let revokeCalls = 0;
    const revokeDeferred = deferred<ShareLink>();
    await openFolderForSharing(user, {
      list_share_links: () => linksResponse,
      copy_text: () => undefined,
      revoke_share_link: () => {
        revokeCalls += 1;
        if (revokeCalls === 1) {
          throw { code: "io_error", message: "failed" };
        }
        return revokeDeferred.promise;
      },
    });
    await user.click(screen.getByRole("tab", { name: /Links/ }));
    expect(await screen.findByText("Q3 report for Alex")).toBeInTheDocument();

    const table = screen.getByRole("table");
    expect(within(table).getByText("Link")).toBeInTheDocument();
    expect(within(table).getByText("Permission")).toBeInTheDocument();
    expect(within(table).getByText("Expiry")).toBeInTheDocument();
    expect(within(table).getByText("Status")).toBeInTheDocument();
    expect(within(table).getByText("Last activity")).toBeInTheDocument();
    expect(within(table).getByText("Actions")).toBeInTheDocument();
    expect(within(table).getByText("Q3 report for Alex")).toBeInTheDocument();
    expect(within(table).getByText("Team handoff")).toBeInTheDocument();
    expect(within(table).getByText("Inbox/")).toBeInTheDocument();
    expect(within(table).getByText("Old handoff")).toBeInTheDocument();
    expect(within(table).getByText("Revoked sample")).toBeInTheDocument();
    expect(within(table).getAllByText("Download")).toHaveLength(4);
    expect(within(table).getByText("Expires in 6 days")).toBeInTheDocument();
    expect(within(table).getByText("Never")).toBeInTheDocument();
    expect(within(table).getByText("Expired 3 days ago")).toBeInTheDocument();
    expect(within(table).getByText("Expired 2 days ago")).toBeInTheDocument();
    expect(within(table).getAllByText("Active")).toHaveLength(2);
    expect(within(table).getByText("Expired")).toBeInTheDocument();
    expect(within(table).getByText("Revoked")).toBeInTheDocument();
    expect(
      within(table).getAllByRole("button", { name: "Revoke" }),
    ).toHaveLength(3);
    expect(
      within(table).getAllByRole("button", { name: "Copy" }),
    ).toHaveLength(4);
    expect(
      within(table).getAllByRole("button", { name: "Edit" }),
    ).toHaveLength(4);
    expect(
      within(table).getAllByRole("button", { name: "Log" }),
    ).toHaveLength(4);
    expect(
      within(table).getAllByRole("button", { name: "Delete" }),
    ).toHaveLength(4);
    expect(
      within(table).queryByRole("button", { name: "Password" }),
    ).not.toBeInTheDocument();
    expect(screen.getByRole("tab", { name: /Links/ })).toHaveTextContent("2");

    const firstRow = screen
      .getByText("Q3 report for Alex")
      .closest("tr") as HTMLElement;
    await user.click(within(firstRow).getByRole("button", { name: "Copy" }));
    expect(callsTo("copy_text").at(-1)?.[1]).toEqual({ text: active1.url });
    expect(await screen.findByText("Copied to clipboard")).toBeInTheDocument();
    expect(
      within(firstRow).getByRole("button", { name: "Copied" }),
    ).toBeInTheDocument();

    await user.click(within(firstRow).getByRole("button", { name: "Revoke" }));
    let dialog = await screen.findByRole("dialog");
    expect(
      within(dialog).getByRole("heading", { name: "Revoke this Share Link?" }),
    ).toBeInTheDocument();
    expect(
      within(dialog).getByText(
        'This link stops working immediately and cannot be restored. Anyone opening it will see "This link is no longer available."',
      ),
    ).toBeInTheDocument();
    expect(
      within(dialog).getByRole("button", { name: "Cancel" }),
    ).toHaveFocus();
    await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(callsTo("revoke_share_link")).toHaveLength(0);

    await user.click(within(firstRow).getByRole("button", { name: "Revoke" }));
    dialog = await screen.findByRole("dialog");
    await user.click(within(dialog).getByRole("button", { name: "Revoke link" }));
    expect(
      await within(dialog).findByText(
        "Couldn't revoke the Share Link. Try again.",
      ),
    ).toBeInTheDocument();
    expect(callsTo("revoke_share_link").at(-1)?.[1]).toEqual({ id: "lnk-1" });

    linksResponse = [
      { ...active1, revoked: true, status: "revoked" as const },
      active2,
      expired,
      revoked,
    ];
    await user.click(within(dialog).getByRole("button", { name: "Revoke link" }));
    expect(
      await within(dialog).findByText("Revoking Share Link…"),
    ).toBeInTheDocument();
    revokeDeferred.resolve({ ...active1, revoked: true, status: "revoked" });
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    await waitFor(() =>
      expect(screen.getByRole("tab", { name: /Links/ })).toHaveTextContent("1"),
    );
  });

  it("shows the empty Links tab with Link Request settings and Go to Contents", async () => {
    const user = userEvent.setup();
    await openFolderForSharing(user, { list_share_links: () => [] });
    await user.click(screen.getByRole("tab", { name: /Links/ }));
    expect(await screen.findByText("No Share Links yet")).toBeInTheDocument();
    expect(screen.queryByText("Reserved for later tickets")).not.toBeInTheDocument();
    expect(screen.queryByText(/Later · #26/)).not.toBeInTheDocument();
    expect(
      await screen.findByRole("heading", { name: "Link Requests" }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("switch", { name: "Allow Client Link Requests" }),
    ).toHaveAttribute("aria-checked", "false");
    expect(screen.queryByRole("button", { name: "Edit" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Log" })).not.toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Share a file or folder" }),
    ).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: /Links/ })).toHaveTextContent("0");

    await user.click(screen.getByRole("button", { name: "Go to Contents" }));
    expect(await screen.findByText("Q3 report.pdf")).toBeInTheDocument();
  });
});

describe("Host link management (#26)", () => {
  const NOW = 1_800_000_000;

  async function openLinksTab(
    user: ReturnType<typeof userEvent.setup>,
    handlers: Record<string, Handler>,
    appProps: { clock?: { nowSeconds: () => number }; refreshIntervalMs?: number } = {},
  ) {
    mockInvoke({
      bootstrap: () =>
        bootstrap({
          startScreen: "home",
          folders: [folder()],
          tailscaleAvailable: true,
          hostService: "running",
        }),
      list_host_folder: () => [
        fileEntry({
          name: "Q3 report.pdf",
          size: 2516582,
          modified: "27 Dec, 16:42",
        }),
      ],
      ...handlers,
    });
    const view = render(<App {...appProps} />);
    const card = await screen.findByRole("article", { name: "Documents" });
    await user.click(within(card).getByRole("button", { name: "Open" }));
    await screen.findByRole("heading", { level: 1, name: "Documents" });
    await user.click(await screen.findByRole("tab", { name: /Links/ }));
    return view;
  }

  it("shows live expiry transitions with the injected clock, last activity and requested links", async () => {
    const user = userEvent.setup();
    let now = NOW;
    const clock = { nowSeconds: () => now };
    const expiring = shareLink({
      id: "lnk-exp",
      label: "Soon expiring",
      target: "soon.pdf",
      createdAt: NOW,
      expiresAt: NOW + 30,
      lastActivityAt: NOW,
      status: "active",
    });
    const requested = shareLink({
      id: "lnk-client",
      kind: "drop",
      label: "Client handoff",
      target: "Inbox",
      targetKind: "folder",
      expiryDays: null,
      createdAt: NOW - 10,
      expiresAt: null,
      lastActivityAt: null,
      requestedBy: "alice@example.com",
      status: "active",
    });
    await openLinksTab(
      user,
      { list_share_links: () => [expiring, requested] },
      { clock, refreshIntervalMs: 10 },
    );

    expect(await screen.findByText("Soon expiring")).toBeInTheDocument();
    const expiringRow = screen
      .getByText("Soon expiring")
      .closest("tr") as HTMLElement;
    expect(within(expiringRow).getByText("Active")).toBeInTheDocument();
    expect(
      within(expiringRow).getByText(formatDisplayTime(NOW)),
    ).toBeInTheDocument();
    const requestedRow = screen
      .getByText("Client handoff")
      .closest("tr") as HTMLElement;
    expect(
      within(requestedRow).getByText("Requested by alice@example.com"),
    ).toBeInTheDocument();
    expect(within(requestedRow).getByText("No activity yet")).toBeInTheDocument();
    for (const name of ["Copy", "Edit", "Log", "Revoke", "Delete"]) {
      expect(
        within(requestedRow).getByRole("button", { name }),
      ).toBeInTheDocument();
    }
    expect(screen.getByRole("tab", { name: /Links/ })).toHaveTextContent("2");

    now = NOW + 31;
    await waitFor(() => {
      const row = screen
        .getByText("Soon expiring")
        .closest("tr") as HTMLElement;
      expect(within(row).getByText("Expired")).toBeInTheDocument();
    });
    expect(screen.getByRole("tab", { name: /Links/ })).toHaveTextContent("1");
  });

  it("edits label, expiry and password with pending error handling and Argon2-backed calls", async () => {
    const user = userEvent.setup();
    const realNow = Math.floor(Date.now() / 1000);
    const linkA = shareLink({
      id: "lnk-a",
      label: "Alpha link",
      target: "alpha.pdf",
      passwordSet: false,
      lastActivityAt: null,
    });
    const linkB = shareLink({
      id: "lnk-b",
      label: "Beta link",
      target: "Inbox",
      targetKind: "folder",
      expiryDays: null,
      expiresAt: null,
      passwordSet: true,
      lastActivityAt: null,
    });
    let linksResponse: ShareLink[] = [linkA, linkB];
    let failNext = false;
    const editCalls: Array<Record<string, unknown>> = [];
    await openLinksTab(user, {
      list_share_links: () => linksResponse,
      edit_share_link: (args) => {
        editCalls.push((args ?? {}) as Record<string, unknown>);
        if (failNext) {
          failNext = false;
          throw { code: "store_error", message: "failed" };
        }
        const id = String(args?.id);
        const current = linksResponse.find((link) => link.id === id)!;
        const label =
          typeof args?.label === "string" && args.label.trim().length > 0
            ? args.label.trim()
            : null;
        const updateExpiry = Boolean(args?.updateExpiry);
        const requestedExpiry =
          args?.expiryDays === null || args?.expiryDays === undefined
            ? null
            : Number(args.expiryDays);
        const expiryDays = updateExpiry ? requestedExpiry : current.expiryDays;
        const expiresAt = updateExpiry
          ? expiryDays === null
            ? null
            : realNow + expiryDays * 86_400 + 10
          : current.expiresAt;
        const passwordSet =
          args?.passwordAction === "set"
            ? true
            : args?.passwordAction === "remove"
              ? false
              : current.passwordSet;
        const updated = {
          ...current,
          label,
          expiryDays,
          expiresAt,
          passwordSet,
        };
        linksResponse = linksResponse.map((link) =>
          link.id === id ? updated : link,
        );
        return updated;
      },
    });

    expect(await screen.findByText("Alpha link")).toBeInTheDocument();
    const alphaRow = screen.getByText("Alpha link").closest("tr") as HTMLElement;
    await user.click(within(alphaRow).getByRole("button", { name: "Edit" }));
    let dialog = await screen.findByRole("dialog");
    expect(
      within(dialog).getByRole("heading", { name: "Edit Share Link" }),
    ).toBeInTheDocument();
    const labelInput = within(dialog).getByLabelText("Label (optional)");
    expect(labelInput).toHaveValue("Alpha link");
    await user.clear(labelInput);
    await user.type(labelInput, "Alpha renamed");
    await user.click(within(dialog).getByRole("button", { name: "Save changes" }));
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    expect(editCalls.at(-1)).toEqual({
      id: "lnk-a",
      label: "Alpha renamed",
      expiryDays: 7,
      updateExpiry: false,
      passwordAction: "keep",
      password: null,
    });
    expect(await screen.findByText("Alpha renamed")).toBeInTheDocument();

    const renamedRow = screen
      .getByText("Alpha renamed")
      .closest("tr") as HTMLElement;
    await user.click(within(renamedRow).getByRole("button", { name: "Edit" }));
    dialog = await screen.findByRole("dialog");
    await user.click(within(dialog).getByRole("radio", { name: "1 day" }));
    await user.type(
      within(dialog).getByLabelText("Password (optional)"),
      "new-pass",
    );
    await user.click(within(dialog).getByRole("button", { name: "Save changes" }));
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    expect(editCalls.at(-1)).toEqual({
      id: "lnk-a",
      label: "Alpha renamed",
      expiryDays: 1,
      updateExpiry: true,
      passwordAction: "set",
      password: "new-pass",
    });
    const updatedAlphaRow = screen
      .getByText("Alpha renamed")
      .closest("tr") as HTMLElement;
    expect(
      within(updatedAlphaRow).getByText("Password protected"),
    ).toBeInTheDocument();
    expect(
      within(updatedAlphaRow).getByText("Expires in 1 day"),
    ).toBeInTheDocument();

    const betaRow = screen.getByText("Beta link").closest("tr") as HTMLElement;
    await user.click(within(betaRow).getByRole("button", { name: "Edit" }));
    dialog = await screen.findByRole("dialog");
    expect(
      within(dialog).getByText("Keep current password"),
    ).toBeInTheDocument();
    await user.click(
      within(dialog).getByRole("radio", { name: "Remove password" }),
    );
    failNext = true;
    await user.click(within(dialog).getByRole("button", { name: "Save changes" }));
    expect(
      await within(dialog).findByText(
        "Couldn't update the Share Link. Try again.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Save changes" }));
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    expect(editCalls.at(-1)).toEqual({
      id: "lnk-b",
      label: "Beta link",
      expiryDays: null,
      updateExpiry: false,
      passwordAction: "remove",
      password: null,
    });
    await waitFor(() =>
      expect(screen.getAllByText("Password protected")).toHaveLength(1),
    );
  });

  it("shows a newest-first activity log with trusted recipient IP and LoginName, and clears it after confirmation", async () => {
    const user = userEvent.setup();
    const logEvents = [
      {
        id: 3,
        linkId: "lnk-a",
        timestamp: NOW + 120,
        event: "upload",
        name: "notes.md",
        sizeBytes: 2048,
        completed: true,
        recipientIp: "203.0.113.5",
        loginName: null,
      },
      {
        id: 2,
        linkId: "lnk-a",
        timestamp: NOW + 60,
        event: "download",
        name: "Inbox",
        sizeBytes: 4096,
        completed: false,
        recipientIp: "127.0.0.1",
        loginName: null,
      },
      {
        id: 1,
        linkId: "lnk-a",
        timestamp: NOW,
        event: "created",
        name: "Inbox",
        sizeBytes: null,
        completed: null,
        recipientIp: null,
        loginName: "alice@example.com",
      },
    ];
    let linksResponse = [
      shareLink({
        id: "lnk-a",
        label: "Alpha link",
        target: "Inbox",
        targetKind: "folder",
        lastActivityAt: NOW + 120,
      }),
    ];
    const clearCalls: Array<Record<string, unknown>> = [];
    await openLinksTab(user, {
      list_share_links: () => linksResponse,
      list_link_events: (args) => {
        expect(args).toEqual({ id: "lnk-a" });
        return logEvents;
      },
      clear_link_events: (args) => {
        clearCalls.push((args ?? {}) as Record<string, unknown>);
        linksResponse = [{ ...linksResponse[0], lastActivityAt: null }];
      },
    });

    const table = await screen.findByRole("table");
    expect(
      within(table).getByText(formatDisplayTime(NOW + 120)),
    ).toBeInTheDocument();
    const row = screen.getByText("Alpha link").closest("tr") as HTMLElement;
    await user.click(within(row).getByRole("button", { name: "Log" }));
    let dialog = await screen.findByRole("dialog");
    expect(
      within(dialog).getByRole("heading", { name: "Activity log" }),
    ).toBeInTheDocument();
    expect(await within(dialog).findByText("Upload")).toBeInTheDocument();
    const logRows = within(dialog).getAllByRole("row");
    expect(logRows).toHaveLength(4);
    expect(within(logRows[1]).getByText("Upload")).toBeInTheDocument();
    expect(within(logRows[1]).getByText("notes.md")).toBeInTheDocument();
    expect(within(logRows[1]).getByText("2.0 KB")).toBeInTheDocument();
    expect(within(logRows[1]).getByText("Completed")).toBeInTheDocument();
    expect(within(logRows[1]).getByText("203.0.113.5")).toBeInTheDocument();
    expect(within(logRows[2]).getByText("Download")).toBeInTheDocument();
    expect(within(logRows[2]).getByText("Not completed")).toBeInTheDocument();
    expect(within(logRows[2]).getByText("127.0.0.1")).toBeInTheDocument();
    expect(within(logRows[3]).getByText("Created")).toBeInTheDocument();
    expect(
      within(logRows[3]).getByText("alice@example.com"),
    ).toBeInTheDocument();
    expect(within(logRows[3]).getAllByText("—")).toHaveLength(2);

    await user.click(within(dialog).getByRole("button", { name: "Clear log" }));
    dialog = await screen.findByRole("dialog");
    expect(
      within(dialog).getByRole("heading", { name: "Clear this activity log?" }),
    ).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
    dialog = await screen.findByRole("dialog");
    expect(
      within(dialog).getByRole("heading", { name: "Activity log" }),
    ).toBeInTheDocument();

    await user.click(within(dialog).getByRole("button", { name: "Clear log" }));
    dialog = await screen.findByRole("dialog");
    await user.click(within(dialog).getByRole("button", { name: "Clear log" }));
    await waitFor(() => expect(clearCalls).toEqual([{ id: "lnk-a" }]));
    await waitFor(() =>
      expect(within(dialog).getByText("No activity yet.")).toBeInTheDocument(),
    );
    expect(
      within(dialog).queryByRole("button", { name: "Clear log" }),
    ).not.toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Close" }));
    await waitFor(() => {
      const updatedRow = screen
        .getByText("Alpha link")
        .closest("tr") as HTMLElement;
      expect(
        within(updatedRow).getByText("No activity yet"),
      ).toBeInTheDocument();
    });
  });

  it("deletes a link only after confirmation with pending and failure states", async () => {
    const user = userEvent.setup();
    let linksResponse = [
      shareLink({ id: "lnk-del", label: "Delete me", target: "notes.md" }),
    ];
    let deleteCalls = 0;
    const deleteDeferred = deferred<void>();
    await openLinksTab(user, {
      list_share_links: () => linksResponse,
      delete_share_link: (args) => {
        expect(args).toEqual({ id: "lnk-del" });
        deleteCalls += 1;
        if (deleteCalls === 1) {
          throw { code: "io_error", message: "failed" };
        }
        return deleteDeferred.promise;
      },
    });

    const row = await screen.findByText("Delete me").then((element) => {
      return element.closest("tr") as HTMLElement;
    });
    await user.click(within(row).getByRole("button", { name: "Delete" }));
    let dialog = await screen.findByRole("dialog");
    expect(
      within(dialog).getByRole("heading", { name: "Delete this Share Link?" }),
    ).toBeInTheDocument();
    expect(
      within(dialog).getByText(
        'This permanently removes the link and its entire activity log. Anyone opening it will see "This link is no longer available."',
      ),
    ).toBeInTheDocument();
    expect(
      within(dialog).getByRole("button", { name: "Cancel" }),
    ).toHaveFocus();
    await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(callsTo("delete_share_link")).toHaveLength(0);

    await user.click(within(row).getByRole("button", { name: "Delete" }));
    dialog = await screen.findByRole("dialog");
    await user.click(within(dialog).getByRole("button", { name: "Delete link" }));
    expect(
      await within(dialog).findByText(
        "Couldn't delete the Share Link. Try again.",
      ),
    ).toBeInTheDocument();

    linksResponse = [];
    await user.click(within(dialog).getByRole("button", { name: "Delete link" }));
    expect(
      await within(dialog).findByText("Deleting Share Link…"),
    ).toBeInTheDocument();
    deleteDeferred.resolve();
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    await waitFor(() =>
      expect(screen.getByText("No Share Links yet")).toBeInTheDocument(),
    );
    expect(screen.getByRole("tab", { name: /Links/ })).toHaveTextContent("0");
  });

  it("persists per-folder Link Request settings with defaults and reload", async () => {
    const user = userEvent.setup();
    let policy = {
      sharedFolderId: "documents",
      requestsEnabled: false,
      allowedKinds: ["download"],
      maxExpiryDays: 7 as number | null,
      passwordRequired: false,
    };
    const setCalls: Array<Record<string, unknown>> = [];
    const handlers: Record<string, Handler> = {
      get_link_request_policy: () => policy,
      set_link_request_policy: (args) => {
        setCalls.push((args ?? {}) as Record<string, unknown>);
        policy = {
          sharedFolderId: String(args?.sharedFolderId ?? "documents"),
          requestsEnabled: Boolean(args?.requestsEnabled),
          allowedKinds: [...((args?.allowedKinds as string[]) ?? [])],
          maxExpiryDays:
            args?.maxExpiryDays === null || args?.maxExpiryDays === undefined
              ? null
              : Number(args.maxExpiryDays),
          passwordRequired: Boolean(args?.passwordRequired),
        };
        return policy;
      },
    };
    const firstView = await openLinksTab(user, handlers);

    const toggle = await screen.findByRole("switch", {
      name: "Allow Client Link Requests",
    });
    expect(toggle).toHaveAttribute("aria-checked", "false");
    expect(screen.queryByLabelText("Maximum expiry")).not.toBeInTheDocument();
    expect(screen.queryByRole("checkbox", { name: "Drop" })).not.toBeInTheDocument();

    await user.click(toggle);
    await waitFor(() => expect(setCalls).toHaveLength(1));
    expect(setCalls[0]).toEqual({
      sharedFolderId: "documents",
      requestsEnabled: true,
      allowedKinds: ["download"],
      maxExpiryDays: 7,
      passwordRequired: false,
    });
    const downloadCheckbox = await screen.findByRole("checkbox", {
      name: "Download",
    });
    expect(downloadCheckbox).toBeChecked();
    expect(downloadCheckbox).toBeDisabled();
    const dropCheckbox = screen.getByRole("checkbox", { name: "Drop" });
    expect(dropCheckbox).not.toBeChecked();

    await user.click(dropCheckbox);
    await waitFor(() => expect(setCalls).toHaveLength(2));
    expect(setCalls[1]).toMatchObject({
      allowedKinds: ["download", "drop"],
    });
    await waitFor(() =>
      expect(screen.getByRole("checkbox", { name: "Drop" })).toBeChecked(),
    );

    await user.click(
      screen.getByRole("switch", { name: "Require a password" }),
    );
    await waitFor(() => expect(setCalls).toHaveLength(3));
    expect(setCalls[2]).toMatchObject({ passwordRequired: true });

    await user.selectOptions(
      screen.getByLabelText("Maximum expiry"),
      "none",
    );
    await waitFor(() => expect(setCalls).toHaveLength(4));
    expect(setCalls[3]).toMatchObject({ maxExpiryDays: null });
    expect(screen.getByLabelText("Maximum expiry")).toHaveValue("none");

    // A fresh render reads the persisted policy back from the store.
    firstView.unmount();
    await openLinksTab(user, handlers);
    const reloadedToggle = await screen.findByRole("switch", {
      name: "Allow Client Link Requests",
    });
    expect(reloadedToggle).toHaveAttribute("aria-checked", "true");
    expect(
      await screen.findByRole("checkbox", { name: "Drop" }),
    ).toBeChecked();
    expect(screen.getByLabelText("Maximum expiry")).toHaveValue("none");
    expect(
      screen.getByRole("switch", { name: "Require a password" }),
    ).toHaveAttribute("aria-checked", "true");
    expect(screen.queryByText("My requests")).not.toBeInTheDocument();
  });
});

describe("Drop Links and uploads Host surface (#25)", () => {
  async function openInboxShareChoice(
    user: ReturnType<typeof userEvent.setup>,
    handlers: Record<string, Handler>,
  ) {
    mockInvoke({
      bootstrap: () =>
        bootstrap({
          startScreen: "home",
          folders: [folder()],
          tailscaleAvailable: true,
          hostService: "running",
        }),
      list_host_folder: () => [
        fileEntry({
          name: "Inbox",
          isDir: true,
          size: null,
          modified: "28 Dec, 09:14",
        }),
        fileEntry({ name: "notes.md" }),
      ],
      list_share_links: () => [],
      ...handlers,
    });
    render(<App />);
    const card = await screen.findByRole("article", { name: "Documents" });
    await user.click(within(card).getByRole("button", { name: "Open" }));
    await screen.findByRole("heading", { level: 1, name: "Documents" });
    await screen.findByText("Inbox");
    const row = screen.getByText("Inbox").closest("tr") as HTMLElement;
    await user.click(within(row).getByRole("button", { name: "Share" }));
    return screen.findByRole("dialog");
  }

  it("enables Drop Link for a folder, creates it with password and warning, and labels untrusted uploads", async () => {
    const user = userEvent.setup();
    const dropLink = shareLink({
      id: "drop-1",
      kind: "drop",
      label: "Send me files",
      target: "Inbox",
      targetKind: "folder",
      passwordSet: true,
      url: "https://host.example.ts.net:10000/s/drop-token",
    });
    let linksResponse: ShareLink[] = [];
    const choice = await openInboxShareChoice(user, {
      get_funnel_status: () => funnelReady(),
      list_share_links: () => linksResponse,
      create_drop_link: () => {
        linksResponse = [dropLink];
        return dropLink;
      },
    });
    const dropButton = within(choice).getByRole("button", { name: "Drop Link" });
    expect(dropButton).toBeEnabled();
    expect(
      within(choice).getByRole("button", { name: "Download Link" }),
    ).toBeEnabled();
    await user.click(dropButton);

    const form = await screen.findByRole("dialog");
    expect(
      within(form).getByRole("heading", { name: "Create a Drop Link" }),
    ).toBeInTheDocument();
    expect(
      within(form).getByText("Target: Inbox/ · Documents"),
    ).toBeInTheDocument();
    expect(
      within(form).getByText(
        "Recipients can upload files into Inbox. They cannot see what is already in the folder. Uploads are untrusted — no antivirus scanning in v1.",
      ),
    ).toBeInTheDocument();
    expect(within(form).getByLabelText("Label (optional)")).toHaveAttribute(
      "placeholder",
      "e.g. Drop files here",
    );
    expect(within(form).getByRole("radio", { name: "7 days" })).toBeChecked();
    expect(within(form).getByLabelText("Password (optional)")).toHaveAttribute(
      "type",
      "password",
    );
    expect(
      within(form).getByText("This link only works while this Host is online."),
    ).toBeInTheDocument();
    expect(within(form).queryByRole("button", { name: "Log" })).not.toBeInTheDocument();
    expect(within(form).queryByRole("button", { name: "Edit" })).not.toBeInTheDocument();

    await user.type(within(form).getByLabelText("Label (optional)"), "Send me files");
    await user.type(within(form).getByLabelText("Password (optional)"), "upload-pass");
    await user.click(within(form).getByRole("button", { name: "Create link" }));

    expect(
      await screen.findByRole("heading", { name: "Share Link created" }),
    ).toBeInTheDocument();
    expect(callsTo("create_drop_link").at(-1)?.[1]).toEqual({
      sharedFolderId: "documents",
      target: "Inbox",
      label: "Send me files",
      expiryDays: 7,
      password: "upload-pass",
    });
    expect(callsTo("create_share_link")).toHaveLength(0);
    expect(
      screen.getByText("Untrusted uploads — no antivirus scanning in v1."),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Done" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    await user.click(screen.getByRole("tab", { name: /Links/ }));
    expect(await screen.findByText("Send me files")).toBeInTheDocument();
    const table = screen.getByRole("table");
    expect(within(table).getByText("Drop")).toBeInTheDocument();
    expect(within(table).getByText("Inbox/")).toBeInTheDocument();
    expect(within(table).getByText("Untrusted uploads")).toBeInTheDocument();
    expect(within(table).getByText("Password protected")).toBeInTheDocument();
    expect(within(table).queryByText("Download")).not.toBeInTheDocument();
  });
});

describe("Client Link Requests (#27)", () => {
  const peerHost = () =>
    hostInfo({
      nodeId: "n-peer",
      displayName: "Peer Host",
      magicDnsName: "peer-host.example.ts.net",
      online: true,
    });

  const entries = () => [
    fileEntry({ name: "notes.md" }),
    fileEntry({
      name: "Inbox",
      isDir: true,
      size: null,
      modified: "28 Dec, 09:14",
    }),
  ];

  async function openClientShare(
    user: ReturnType<typeof userEvent.setup>,
    handlers: Record<string, Handler>,
    share = "my folder (1)",
  ) {
    mockInvoke({
      bootstrap: () =>
        bootstrap({
          startScreen: "home",
          folders: [],
          tailscaleAvailable: true,
          hosts: [peerHost()],
        }),
      discover_hosts: () => [peerHost()],
      client_list_shares: () => [share],
      client_list_folder: () => entries(),
      ...handlers,
    });
    const view = render(<App />);
    await user.click(
      await screen.findByRole("button", { name: /Devices/ }),
    );
    const hostRow = await screen.findByRole("listitem", { name: "Peer Host" });
    await user.click(within(hostRow).getByRole("button", { name: "Open" }));
    await user.click(await screen.findByRole("button", { name: "Open" }));
    await screen.findByText("notes.md");
    return view;
  }

  async function openRequestDialog(
    user: ReturnType<typeof userEvent.setup>,
    entryName: string,
  ) {
    const row = screen.getByText(entryName).closest("tr") as HTMLElement;
    await user.click(within(row).getByRole("button", { name: "Share" }));
    return screen.findByRole("dialog");
  }

  it("offers only policy-allowed options, requires a password and grants a copyable link", async () => {
    const user = userEvent.setup();
    const submitDeferred = deferred<{
      granted: boolean;
      request: LinkRequestItem | null;
      reason: string | null;
      message: string | null;
    }>();
    const submitCalls: Array<Record<string, unknown>> = [];
    const policyCalls: Array<Record<string, unknown>> = [];
    let requests: LinkRequestItem[] = [];
    const grantedRequest = linkRequestItem({
      id: "req-granted",
      target: "notes.md",
      kind: "download",
      status: "active",
      shareLink: {
        token: "granted-token",
        path: "/s/granted-token",
        kind: "download",
        sharedFolderId: "my folder (1)",
        target: "notes.md",
        expiryDays: 7,
        status: "active",
        expiresAt: new Date(Date.now() + 7 * 86_400 * 1000)
          .toISOString()
          .replace(/\.\d{3}Z$/, "Z"),
        url: "https://host.example.ts.net/s/granted-token",
      },
    });
    await openClientShare(user, {
      client_get_link_request_policy: (args) => {
        policyCalls.push((args ?? {}) as Record<string, unknown>);
        return linkRequestPolicy({
          allowedKinds: ["download"],
          maxExpiryDays: 7,
          passwordRequired: true,
        });
      },
      client_submit_link_request: (args) => {
        submitCalls.push((args ?? {}) as Record<string, unknown>);
        return submitDeferred.promise;
      },
      client_list_link_requests: () => requests,
      copy_text: () => undefined,
    });

    const dialog = await openRequestDialog(user, "notes.md");
    expect(
      within(dialog).getByRole("heading", { name: "Request a link" }),
    ).toBeInTheDocument();
    expect(
      within(dialog).getByText("Target: notes.md · My folder (1)"),
    ).toBeInTheDocument();
    expect(policyCalls.at(-1)).toEqual({
      host: "peer-host.example.ts.net",
      sharedFolderId: "my folder (1)",
    });

    const download = await within(dialog).findByRole("radio", {
      name: "Download Link",
    });
    const drop = within(dialog).getByRole("radio", { name: "Drop Link" });
    expect(download).toBeEnabled();
    expect(download).toBeChecked();
    expect(drop).toBeDisabled();
    expect(
      within(dialog).getByText(
        "Drop Links aren't allowed for this Shared Folder.",
      ),
    ).toBeInTheDocument();

    const oneDay = within(dialog).getByRole("radio", { name: "1 day" });
    const sevenDays = within(dialog).getByRole("radio", { name: "7 days" });
    const thirtyDays = within(dialog).getByRole("radio", { name: "30 days" });
    const never = within(dialog).getByRole("radio", { name: "Never" });
    expect(oneDay).toBeEnabled();
    expect(sevenDays).toBeChecked();
    expect(thirtyDays).toBeDisabled();
    expect(never).toBeDisabled();
    expect(
      within(dialog).getByText(
        "This Shared Folder allows expiry up to 7 days.",
      ),
    ).toBeInTheDocument();

    expect(within(dialog).getByLabelText("Password")).toBeInTheDocument();
    expect(
      within(dialog).getByText(
        "This Shared Folder requires a password for Link Requests.",
      ),
    ).toBeInTheDocument();
    const send = within(dialog).getByRole("button", { name: "Send request" });
    expect(send).toBeDisabled();
    await user.type(within(dialog).getByLabelText("Password"), "letmein");
    expect(send).toBeEnabled();
    await user.click(send);

    expect(
      await within(dialog).findByText("Sending request…"),
    ).toBeInTheDocument();
    expect(submitCalls.at(-1)).toEqual({
      host: "peer-host.example.ts.net",
      sharedFolderId: "my folder (1)",
      target: "notes.md",
      kind: "download",
      expiryDays: 7,
      password: "letmein",
    });

    requests = [grantedRequest];
    submitDeferred.resolve({
      granted: true,
      request: grantedRequest,
      reason: null,
      message: null,
    });

    expect(
      await within(dialog).findByRole("heading", {
        name: "Share Link created",
      }),
    ).toBeInTheDocument();
    const urlInput = within(dialog).getByLabelText("Link");
    expect(urlInput).toHaveValue(grantedRequest.shareLink.url);
    expect(urlInput).toHaveAttribute("readonly");
    await user.click(
      within(dialog).getByRole("button", { name: "Copy link" }),
    );
    expect(callsTo("copy_text").at(-1)?.[1]).toEqual({
      text: grantedRequest.shareLink.url,
    });
    expect(
      await within(dialog).findByText("Copied to clipboard"),
    ).toBeInTheDocument();
    expect(
      within(dialog).getByText("This link only works while this Host is online."),
    ).toBeInTheDocument();
    await waitFor(() =>
      expect(callsTo("client_list_link_requests").length).toBeGreaterThanOrEqual(2),
    );

    await user.click(within(dialog).getByRole("button", { name: "Done" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    const myRequests = screen.getByRole("region", { name: "My requests" });
    expect(await within(myRequests).findByText("notes.md")).toBeInTheDocument();
    expect(within(myRequests).getByText("Active")).toBeInTheDocument();
  });

  it("disables Drop on a file with a hint, surfaces a Host denial, and allows Drop on a folder", async () => {
    const user = userEvent.setup();
    const dropCalls: Array<Record<string, unknown>> = [];
    let requests: LinkRequestItem[] = [];
    let denyDrop = true;
    await openClientShare(user, {
      client_get_link_request_policy: () =>
        linkRequestPolicy({
          allowedKinds: ["download", "drop"],
          maxExpiryDays: null,
          passwordRequired: false,
        }),
      client_submit_link_request: (args) => {
        dropCalls.push((args ?? {}) as Record<string, unknown>);
        if (denyDrop) {
          return {
            granted: false,
            request: null,
            reason: "kind_not_allowed",
            message: "That link kind is not allowed for this Shared Folder.",
          };
        }
        const kind = String(args?.kind);
        const target = String(args?.target);
        const item = linkRequestItem({
          id: `req-${kind}`,
          target,
          kind,
          status: "active",
          shareLink: {
            token: `${kind}-token`,
            path: `/s/${kind}-token`,
            kind,
            sharedFolderId: "my folder (1)",
            target,
            expiryDays: 7,
            status: "active",
            expiresAt: new Date(Date.now() + 7 * 86_400 * 1000)
              .toISOString()
              .replace(/\.\d{3}Z$/, "Z"),
            url: `https://host.example.ts.net/s/${kind}-token`,
          },
        });
        requests = [item];
        return { granted: true, request: item, reason: null, message: null };
      },
      client_list_link_requests: () => requests,
    });

    let dialog = await openRequestDialog(user, "notes.md");
    expect(
      await within(dialog).findByRole("radio", { name: "Drop Link" }),
    ).toBeDisabled();
    expect(
      within(dialog).getByText("Drop Links are only available for folders."),
    ).toBeInTheDocument();
    expect(
      within(dialog).getByRole("radio", { name: "30 days" }),
    ).toBeEnabled();
    expect(within(dialog).getByRole("radio", { name: "Never" })).toBeEnabled();
    expect(within(dialog).getByRole("radio", { name: "7 days" })).toBeChecked();
    expect(within(dialog).getByLabelText("Password (optional)")).toBeInTheDocument();
    expect(
      within(dialog).queryByText(/allows expiry up to/),
    ).not.toBeInTheDocument();

    await user.click(
      within(dialog).getByRole("button", { name: "Send request" }),
    );
    expect(
      await within(dialog).findByText("Request refused"),
    ).toBeInTheDocument();
    expect(
      within(dialog).getByText(
        "That link kind is not allowed for this Shared Folder.",
      ),
    ).toBeInTheDocument();
    expect(dropCalls.at(-1)).toEqual({
      host: "peer-host.example.ts.net",
      sharedFolderId: "my folder (1)",
      target: "notes.md",
      kind: "download",
      expiryDays: 7,
      password: null,
    });
    expect(callsTo("client_list_link_requests")).toHaveLength(1);
    await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();

    denyDrop = false;
    dialog = await openRequestDialog(user, "Inbox");
    const dropRadio = within(dialog).getByRole("radio", { name: "Drop Link" });
    expect(dropRadio).toBeEnabled();
    await user.click(dropRadio);
    expect(dropRadio).toBeChecked();
    await user.click(
      within(dialog).getByRole("button", { name: "Send request" }),
    );
    expect(
      await within(dialog).findByRole("heading", {
        name: "Share Link created",
      }),
    ).toBeInTheDocument();
    expect(dropCalls.at(-1)).toEqual({
      host: "peer-host.example.ts.net",
      sharedFolderId: "my folder (1)",
      target: "Inbox",
      kind: "drop",
      expiryDays: 7,
      password: null,
    });
    expect(
      within(dialog).getByText(
        "Untrusted uploads — no antivirus scanning in v1.",
      ),
    ).toBeInTheDocument();
  });

  it("shows requests-off, not-found, forbidden and offline (Retry) policy states", async () => {
    const user = userEvent.setup();
    let view = await openClientShare(user, {
      client_get_link_request_policy: () =>
        linkRequestPolicy({ requestsEnabled: false }),
    });
    let dialog = await openRequestDialog(user, "notes.md");
    expect(
      await within(dialog).findByText(
        /Link Requests are off for this Shared Folder\./,
      ),
    ).toBeInTheDocument();
    expect(within(dialog).queryByRole("radio")).not.toBeInTheDocument();
    expect(
      within(dialog).queryByRole("button", { name: "Send request" }),
    ).not.toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Close" }));
    view.unmount();

    view = await openClientShare(user, {
      client_get_link_request_policy: () => {
        throw { code: "not_found", message: "missing" };
      },
    });
    dialog = await openRequestDialog(user, "notes.md");
    expect(
      await within(dialog).findByText(
        "This Shared Folder is unavailable for Link Requests.",
      ),
    ).toBeInTheDocument();
    expect(within(dialog).queryByRole("radio")).not.toBeInTheDocument();
    expect(
      within(dialog).queryByRole("button", { name: "Retry" }),
    ).not.toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Close" }));
    view.unmount();

    view = await openClientShare(user, {
      client_get_link_request_policy: () => {
        throw { code: "forbidden", message: "not a member" };
      },
    });
    dialog = await openRequestDialog(user, "notes.md");
    expect(
      await within(dialog).findByText(
        "Only members of this Tailnet can request links from this Host.",
      ),
    ).toBeInTheDocument();
    expect(within(dialog).queryByRole("radio")).not.toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Close" }));
    view.unmount();

    let policyAttempts = 0;
    view = await openClientShare(user, {
      client_get_link_request_policy: () => {
        policyAttempts += 1;
        if (policyAttempts === 1) {
          throw { code: "host_offline", message: "offline" };
        }
        return linkRequestPolicy({
          allowedKinds: ["download"],
          maxExpiryDays: 7,
        });
      },
    });
    dialog = await openRequestDialog(user, "notes.md");
    expect(
      await within(dialog).findByText(
        "The Host is offline. Link Requests need TailCloud and Tailscale running on the Host.",
      ),
    ).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Retry" }));
    expect(
      await within(dialog).findByRole("radio", { name: "Download Link" }),
    ).toBeInTheDocument();
    view.unmount();
  });

  it("shows My requests for this Shared Folder only, handles statuses, copy, empty, errors and Retry", async () => {
    const user = userEvent.setup();
    let requests: LinkRequestItem[] = [];
    let failList = false;
    const active = linkRequestItem({ id: "req-active" });
    const expired = linkRequestItem({
      id: "req-expired",
      target: "Inbox",
      kind: "drop",
      expiryDays: 1,
      status: "expired",
      expiresAt: "2020-01-01T00:00:00Z",
      shareLink: {
        token: "expired-token",
        path: "/s/expired-token",
        kind: "drop",
        sharedFolderId: "my folder (1)",
        target: "Inbox",
        expiryDays: 1,
        status: "expired",
        expiresAt: "2020-01-01T00:00:00Z",
        url: "https://host.example.ts.net/s/expired-token",
      },
    });
    const revoked = linkRequestItem({
      id: "req-revoked",
      target: "old.pdf",
      status: "revoked",
      shareLink: {
        token: "revoked-token",
        path: "/s/revoked-token",
        kind: "download",
        sharedFolderId: "my folder (1)",
        target: "old.pdf",
        expiryDays: 7,
        status: "revoked",
        expiresAt: null,
        url: "https://host.example.ts.net/s/revoked-token",
      },
    });
    const otherFolder = linkRequestItem({
      id: "req-other",
      sharedFolderId: "other folder",
      target: "other.pdf",
    });
    await openClientShare(user, {
      client_list_link_requests: () => {
        if (failList) {
          throw { code: "host_offline", message: "offline" };
        }
        return requests;
      },
      copy_text: () => undefined,
    });

    const myRequests = screen.getByRole("region", { name: "My requests" });
    expect(
      await within(myRequests).findByText(/No Link Requests yet\./),
    ).toBeInTheDocument();
    expect(
      within(myRequests).getByText("No Link Requests yet. Use Share on a file or folder to request a Download or Drop Link from this Host."),
    ).toBeInTheDocument();

    requests = [active, expired, revoked, otherFolder];
    await user.click(within(myRequests).getByRole("button", { name: "Refresh" }));
    await waitFor(() =>
      expect(within(myRequests).getByText("notes.md")).toBeInTheDocument(),
    );
    expect(within(myRequests).getByText("old.pdf")).toBeInTheDocument();
    expect(within(myRequests).queryByText("other.pdf")).not.toBeInTheDocument();
    expect(within(myRequests).getAllByText("Download")).toHaveLength(2);
    expect(within(myRequests).getByText("Drop")).toBeInTheDocument();
    expect(within(myRequests).getByText("Active")).toBeInTheDocument();
    expect(within(myRequests).getByText("Expired")).toBeInTheDocument();
    expect(within(myRequests).getByText("Revoked")).toBeInTheDocument();
    expect(
      within(myRequests).queryByRole("button", { name: "Revoke" }),
    ).not.toBeInTheDocument();
    expect(
      within(myRequests).queryByRole("button", { name: "Delete" }),
    ).not.toBeInTheDocument();

    const activeRow = within(myRequests)
      .getByText("notes.md")
      .closest("tr") as HTMLElement;
    await user.click(within(activeRow).getByRole("button", { name: "Copy" }));
    expect(callsTo("copy_text").at(-1)?.[1]).toEqual({
      text: active.shareLink.url,
    });
    expect(
      await within(myRequests).findByText("Copied to clipboard"),
    ).toBeInTheDocument();

    failList = true;
    await user.click(within(myRequests).getByRole("button", { name: "Refresh" }));
    expect(
      await within(myRequests).findByText(
        "The Host is offline. My requests need TailCloud and Tailscale running on the Host.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText("Select one or more files to upload to this folder."),
    ).toBeInTheDocument();
    expect(screen.getAllByText("notes.md").length).toBeGreaterThanOrEqual(1);

    failList = false;
    requests = [
      { ...active, status: "revoked", shareLink: { ...active.shareLink, status: "revoked" } },
    ];
    await user.click(within(myRequests).getByRole("button", { name: "Retry" }));
    await waitFor(
      () =>
        expect(
          within(myRequests).getByRole("button", { name: "Copy" }),
        ).toBeEnabled(),
      { timeout: 2500 },
    );
    expect(within(myRequests).queryByText("Expired")).not.toBeInTheDocument();
    expect(within(myRequests).getByText("Revoked")).toBeInTheDocument();
  });

  it("explains when a granted link has no Funnel URL yet and disables Copy", async () => {
    const user = userEvent.setup();
    let requests: LinkRequestItem[] = [];
    const noUrl = linkRequestItem({ id: "req-no-url" });
    noUrl.shareLink = { ...noUrl.shareLink, url: "" };
    await openClientShare(user, {
      client_get_link_request_policy: () =>
        linkRequestPolicy({
          allowedKinds: ["download"],
          maxExpiryDays: 7,
        }),
      client_submit_link_request: () => {
        requests = [noUrl];
        return {
          granted: true,
          request: noUrl,
          reason: null,
          message: null,
        };
      },
      client_list_link_requests: () => requests,
    });
    const dialog = await openRequestDialog(user, "notes.md");
    const send = await within(dialog).findByRole("button", {
      name: "Send request",
    });
    expect(send).toBeEnabled();
    await user.click(send);
    expect(
      await within(dialog).findByText(/hasn't made this link ready to copy yet/),
    ).toBeInTheDocument();
    expect(
      within(dialog).queryByRole("button", { name: "Copy link" }),
    ).not.toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Done" }));
    const myRequests = screen.getByRole("region", { name: "My requests" });
    expect(await within(myRequests).findByText("notes.md")).toBeInTheDocument();
    expect(within(myRequests).getByRole("button", { name: "Copy" })).toBeDisabled();
    expect(
      within(myRequests).getByText(
        "The Host hasn't made this link ready to copy yet.",
      ),
    ).toBeInTheDocument();
  });

  it("sends the nested target path relative to the Shared Folder root", async () => {
    const user = userEvent.setup();
    const submitCalls: Array<Record<string, unknown>> = [];
    mockInvoke({
      bootstrap: () =>
        bootstrap({
          startScreen: "home",
          folders: [],
          tailscaleAvailable: true,
          hosts: [peerHost()],
        }),
      discover_hosts: () => [peerHost()],
      client_list_shares: () => ["my folder (1)"],
      client_list_folder: (args) => {
        const path = (args?.path as string[]) ?? [];
        if (path.length === 0) {
          return entries();
        }
        return [fileEntry({ name: "inside.txt" })];
      },
      client_get_link_request_policy: () =>
        linkRequestPolicy({
          allowedKinds: ["download"],
          maxExpiryDays: 7,
        }),
      client_submit_link_request: (args) => {
        submitCalls.push((args ?? {}) as Record<string, unknown>);
        return {
          granted: false,
          request: null,
          reason: "kind_not_allowed",
          message: "Nope.",
        };
      },
    });
    render(<App />);
    await user.click(await screen.findByRole("button", { name: /Devices/ }));
    const hostRow = await screen.findByRole("listitem", { name: "Peer Host" });
    await user.click(within(hostRow).getByRole("button", { name: "Open" }));
    await user.click(await screen.findByRole("button", { name: "Open" }));
    await screen.findByText("notes.md");
    await user.click(screen.getByRole("button", { name: "Inbox" }));
    expect(await screen.findByText("inside.txt")).toBeInTheDocument();
    const row = screen.getByText("inside.txt").closest("tr") as HTMLElement;
    await user.click(within(row).getByRole("button", { name: "Share" }));
    const dialog = await screen.findByRole("dialog");
    expect(
      await within(dialog).findByRole("radio", { name: "Download Link" }),
    ).toBeInTheDocument();
    await user.click(
      within(dialog).getByRole("button", { name: "Send request" }),
    );
    await waitFor(() => expect(submitCalls).toHaveLength(1));
    expect(submitCalls[0]).toMatchObject({
      sharedFolderId: "my folder (1)",
      target: "Inbox/inside.txt",
      kind: "download",
      expiryDays: 7,
    });
  });
});

describe("Mobile Client shell (#28)", () => {
  const mobileHost = (overrides: Partial<HostInfo> = {}) =>
    hostInfo({
      nodeId: "n-host-a",
      displayName: "Host A",
      magicDnsName: "host-a.tail123.ts.net",
      online: true,
      ...overrides,
    });

  function mobileBootstrap(overrides: Partial<Bootstrap> = {}): Bootstrap {
    return bootstrap({
      platform: "mobile",
      startScreen: "devices",
      tailscaleAvailable: true,
      tailscaleState: "connected",
      settings: { launchAtLogin: false, alertsEnabled: false, autoUpdateEnabled: false },
      ...overrides,
    });
  }

  it("shows the mobile Hosts list, empty state, offline state, node-id prompt and no Host controls", async () => {
    const user = userEvent.setup();
    let hostsNow: HostInfo[] = [];
    const confirmCalls: Array<Record<string, unknown>> = [];
    const rejectCalls: Array<Record<string, unknown>> = [];
    mockInvoke({
      bootstrap: () => mobileBootstrap({ hosts: [] }),
      discover_hosts: () => hostsNow,
      confirm_host_node_change: (args) => {
        confirmCalls.push((args ?? {}) as Record<string, unknown>);
        hostsNow = hostsNow.map((host) => ({
          ...host,
          nodeId: host.pendingNodeId ?? host.nodeId,
          pendingNodeId: null,
        }));
        return hostsNow;
      },
      reject_host_node_change: (args) => {
        rejectCalls.push((args ?? {}) as Record<string, unknown>);
        hostsNow = hostsNow.map((host) => ({ ...host, pendingNodeId: null }));
        return hostsNow;
      },
    });
    render(<App />);

    expect(
      await screen.findByRole("heading", { level: 1, name: "Hosts" }),
    ).toBeInTheDocument();
    expect(await screen.findByText("No hosts found")).toBeInTheDocument();
    expect(
      screen.getByText(/check\s+that Tailscale ACLs or a firewall/),
    ).toBeInTheDocument();
    // Host-only surfaces are absent on mobile.
    expect(screen.queryByText("Shared folders")).not.toBeInTheDocument();
    expect(screen.queryByText("Attach a folder")).not.toBeInTheDocument();
    expect(screen.queryByText("Settings")).not.toBeInTheDocument();

    hostsNow = [
      mobileHost(),
      mobileHost({
        nodeId: "n-host-b",
        displayName: "Host B",
        magicDnsName: "host-b.tail123.ts.net",
        online: false,
        lastSeen: Math.floor(Date.now() / 1000) - 120,
      }),
    ];
    await user.click(
      screen.getAllByRole("button", { name: "Refresh" })[0],
    );
    const onlineRow = await screen.findByRole("listitem", {
      name: "Host A",
    });
    expect(within(onlineRow).getByText("Online")).toBeInTheDocument();
    expect(within(onlineRow).getByRole("button", { name: "Open" })).toBeEnabled();
    const offlineRow = screen.getByRole("listitem", { name: "Host B" });
    expect(within(offlineRow).getByText("Offline")).toBeInTheDocument();
    expect(within(offlineRow).getByText(/last seen/)).toBeInTheDocument();
    expect(within(offlineRow).getByRole("button", { name: "Open" })).toBeDisabled();

    // A changed node id pauses the host behind a confirmation dialog.
    hostsNow = [
      mobileHost({ pendingNodeId: "n-host-new" }),
      ...hostsNow.slice(1),
    ];
    await user.click(
      screen.getAllByRole("button", { name: "Refresh" })[0],
    );
    let dialog = await screen.findByRole("dialog");
    expect(
      within(dialog).getByRole("heading", { name: "Host identity changed" }),
    ).toBeInTheDocument();
    expect(
      within(dialog).getByRole("button", { name: "Don't connect" }),
    ).toHaveFocus();
    await user.click(
      within(dialog).getByRole("button", { name: "Trust this Host" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    expect(confirmCalls).toEqual([{ host: "host-a.tail123.ts.net" }]);
    expect(
      within(screen.getByRole("listitem", { name: "Host A" })).getByRole(
        "button",
        { name: "Open" },
      ),
    ).toBeEnabled();

    hostsNow = [
      mobileHost({ nodeId: "n-host-new", pendingNodeId: "n-host-newer" }),
      ...hostsNow.slice(1),
    ];
    await user.click(
      screen.getAllByRole("button", { name: "Refresh" })[0],
    );
    dialog = await screen.findByRole("dialog");
    await user.click(
      within(dialog).getByRole("button", { name: "Don't connect" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    expect(rejectCalls).toEqual([{ host: "host-a.tail123.ts.net" }]);
  });

  it("uploads files shared into the app from the mobile OS share sheet", async () => {
    const user = userEvent.setup();
    let takeCalls = 0;
    const uploadCalls: Array<Record<string, unknown>> = [];
    mockInvoke({
      bootstrap: () =>
        mobileBootstrap({
          hosts: [mobileHost()],
        }),
      discover_hosts: () => [mobileHost()],
      client_list_shares: () => ["my folder (1)"],
      client_list_folder: () => [fileEntry({ name: "notes.md" })],
      mobile_take_shared_files: () => {
        takeCalls += 1;
        return takeCalls === 1 ? ["/cache/shared-uploads/a.txt"] : [];
      },
      client_upload_file: (args) => {
        uploadCalls.push((args ?? {}) as Record<string, unknown>);
      },
    });
    render(<App />);
    const hostRow = await screen.findByRole("listitem", { name: "Host A" });
    await user.click(within(hostRow).getByRole("button", { name: "Open" }));
    await user.click(await screen.findByRole("button", { name: "Open" }));
    await screen.findByText("notes.md");

    expect(
      await screen.findByText(/1 file shared to TailCloud\./),
    ).toBeInTheDocument();
    await user.click(
      screen.getByRole("button", { name: "Upload shared files" }),
    );
    await waitFor(() =>
      expect(uploadCalls).toEqual([
        {
          host: "host-a.tail123.ts.net",
          share: "my folder (1)",
          path: [],
          localPath: "/cache/shared-uploads/a.txt",
        },
      ]),
    );
    await waitFor(() =>
      expect(
        screen.queryByText(/shared to TailCloud\./),
      ).not.toBeInTheDocument(),
    );
  });

  it("reuses Client file actions and Link Requests/My requests on mobile", async () => {
    const user = userEvent.setup();
    const submitCalls: Array<Record<string, unknown>> = [];
    let requests: LinkRequestItem[] = [];
    const granted = linkRequestItem({ id: "req-mobile" });
    mockInvoke({
      bootstrap: () =>
        mobileBootstrap({
          hosts: [mobileHost()],
        }),
      discover_hosts: () => [mobileHost()],
      client_list_shares: () => ["my folder (1)"],
      client_list_folder: () => [
        fileEntry({ name: "notes.md" }),
        fileEntry({ name: "Inbox", isDir: true, size: null }),
      ],
      client_download_file: () => undefined,
      client_create_folder: () => undefined,
      client_list_link_requests: () => requests,
      client_get_link_request_policy: () =>
        linkRequestPolicy({
          allowedKinds: ["download"],
          maxExpiryDays: 7,
          passwordRequired: false,
        }),
      client_submit_link_request: (args) => {
        submitCalls.push((args ?? {}) as Record<string, unknown>);
        requests = [granted];
        return { granted: true, request: granted, reason: null, message: null };
      },
      copy_text: () => undefined,
    });
    render(<App />);
    const hostRow = await screen.findByRole("listitem", { name: "Host A" });
    await user.click(within(hostRow).getByRole("button", { name: "Open" }));
    await user.click(await screen.findByRole("button", { name: "Open" }));
    await screen.findByText("notes.md");

    // Normal Client file actions remain available on mobile.
    const row = screen.getByText("notes.md").closest("tr") as HTMLElement;
    expect(within(row).getByRole("button", { name: "Share" })).toBeEnabled();
    await user.click(
      screen.getByRole("button", { name: "Actions for notes.md" }),
    );
    expect(
      screen.getByRole("menuitem", { name: "Download / Open" }),
    ).toBeInTheDocument();
    expect(screen.getByRole("menuitem", { name: "Rename" })).toBeInTheDocument();
    expect(screen.getByRole("menuitem", { name: "Delete" })).toBeInTheDocument();

    await user.click(within(row).getByRole("button", { name: "Share" }));
    const dialog = await screen.findByRole("dialog");
    const download = await within(dialog).findByRole("radio", {
      name: "Download Link",
    });
    expect(download).toBeChecked();
    await user.click(
      within(dialog).getByRole("button", { name: "Send request" }),
    );
    expect(
      await within(dialog).findByRole("heading", { name: "Share Link created" }),
    ).toBeInTheDocument();
    expect(submitCalls[0]).toMatchObject({
      host: "host-a.tail123.ts.net",
      sharedFolderId: "my folder (1)",
      target: "notes.md",
      kind: "download",
      expiryDays: 7,
    });
    await user.click(within(dialog).getByRole("button", { name: "Done" }));
    const myRequests = screen.getByRole("region", { name: "My requests" });
    expect(await within(myRequests).findByText("notes.md")).toBeInTheDocument();
    expect(within(myRequests).getByText("Active")).toBeInTheDocument();
  });
});
