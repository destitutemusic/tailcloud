import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { WelcomeScreen } from "./WelcomeScreen";

describe("WelcomeScreen", () => {
  it("shows the brief copy and starts onboarding on Get started", async () => {
    const user = userEvent.setup();
    const onGetStarted = vi.fn();
    render(<WelcomeScreen onGetStarted={onGetStarted} />);

    expect(
      screen.getByRole("heading", {
        level: 1,
        name: "Your folders, on your other devices.",
      }),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "TailCloud shares folders on this computer with your Tailnet, and lets you send files to people outside it with a link.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Requires Tailscale. No accounts, no telemetry, nothing uploaded to us.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByText("TAILCLOUD · FIRST RUN")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Get started" }));
    expect(onGetStarted).toHaveBeenCalledTimes(1);
  });
});
