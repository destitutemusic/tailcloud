import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { WelcomeScreen } from "./WelcomeScreen";

describe("WelcomeScreen", () => {
  it("explains TailCloud in one line and offers Get started", () => {
    render(<WelcomeScreen />);

    expect(
      screen.getByRole("heading", { level: 1, name: "TailCloud" }),
    ).toBeInTheDocument();
    expect(screen.getByText(/private cloud/i)).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Get started" }),
    ).toBeEnabled();
  });
});
