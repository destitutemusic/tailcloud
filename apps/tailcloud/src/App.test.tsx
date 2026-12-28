import { invoke } from "@tauri-apps/api/core";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import App from "./App";
import type { Bootstrap, HostInfo, Readiness, SharedFolder } from "./lib/bridge";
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
  return {
    startScreen: "welcome",
    folders: [],
    settings: { launchAtLogin: true, alertsEnabled: true },
    tailscaleAvailable: false,
    hostService: "stopped",
    hosts: [],
    ...overrides,
  };
}

const ready: Readiness = { state: "ready", version: "1.104.7" };

const defaultHandlers: Record<string, Handler> = {
  discover_hosts: () => [],
  ensure_host_service: () => ({ state: "stopped" }),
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

function folder(overrides: Partial<SharedFolder> = {}): SharedFolder {
  return {
    sharedFolderId: "documents",
    name: "Documents",
    path: "/home/user/Documents",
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
        "Tailscale is off. Start Tailscale to reach your Tailnet.",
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
        return { launchAtLogin: launchSetting, alertsEnabled: true };
      },
      set_alerts_enabled: (args) => ({
        launchAtLogin: launchSetting,
        alertsEnabled: Boolean(args?.enabled),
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
    expect(within(onlineRow).getByRole("button", { name: "Open" })).toBeDisabled();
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
});
