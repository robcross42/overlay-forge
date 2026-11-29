// @vitest-environment jsdom
import React from "react";
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, it, expect, vi } from "vitest";
import { App } from "./App";
const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  isTauri: vi.fn(() => true),
}));
vi.mock("@tauri-apps/api/core", () => mocks);
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
}));
const snapshot = {
  items: [],
  total: 0,
  totals: [],
  proceeds: [],
  counts: [{ positions: 0, cards: 0, unpriced: 0 }],
  runs: [],
  providers: [
    { name: "eBay", available: false, reason: "Live access unavailable" },
  ],
};
beforeEach(() => {
  mocks.isTauri.mockReturnValue(true);
  mocks.invoke.mockReset().mockImplementation(async (command) => {
    if (command === "resale_snapshot")
      return { holdings: [], events: [], summaries: [] };
    if (command === "epack_collection" || command === "research_collection")
      return {
        account_key: "fixture",
        total: 290,
        missing: 0,
        last_sync: "2026-09-08",
        cards: [
          {
            template_id: "a",
            display_name: "Synthetic Player",
            owned: 3,
            pricing: {
              fixed: [],
              auction: [],
              sold: [],
              fixed_at: null,
              auction_at: null,
            },
            front_image_url: null,
            back_image_url: null,
          },
        ],
      };
    if (command === "epack_auth_status") return { authenticated: false };
    if (command === "market_status") return { ebay_configured: false };
    return snapshot;
  });
});
afterEach(cleanup);
describe("desktop interactions", () => {
  it("shows actionable startup errors", async () => {
    mocks.invoke.mockRejectedValue("Database newer than app");
    render(<App />);
    expect((await screen.findByRole("alert")).textContent).toContain(
      "Database newer than app",
    );
  });
  it("disables persistence in a browser preview", () => {
    mocks.isTauri.mockReturnValue(false);
    render(<App />);
    expect(screen.getByText(/Desktop connection required/)).toBeTruthy();
    expect(
      (
        screen.getByRole("button", {
          name: "Import inventory",
        }) as HTMLButtonElement
      ).matches(":disabled"),
    ).toBe(true);
  });
  it("saves a validated manual draft through the native boundary", async () => {
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: "Add card" }));
    for (const [name, value] of [
      ["player", "Test Player"],
      ["season", "2025-26"],
      ["set name", "Test Set"],
      ["card number", "1"],
    ]) {
      fireEvent.change(screen.getByLabelText(name), { target: { value } });
    }
    fireEvent.click(screen.getByRole("button", { name: "Save card" }));
    await waitFor(() =>
      expect(mocks.invoke).toHaveBeenCalledWith(
        "save_position",
        expect.objectContaining({
          id: null,
          position: expect.objectContaining({
            card: expect.objectContaining({
              player: "Test Player",
              card_number: "1",
            }),
          }),
        }),
      ),
    );
    expect(
      await screen.findByText("Card added to your collection."),
    ).toBeTruthy();
  });
  it("opens marketplace holdings by default and preserves historical e-Pack navigation", async () => {
    render(<App />);
    expect(
      await screen.findByText("0 holdings · 0 available cards"),
    ).toBeTruthy();
    expect(
      screen.getByRole("button", { name: "Import inventory" }),
    ).toBeTruthy();
    expect(screen.queryByText("MANUAL INVENTORY CARDS")).toBeNull();
    expect(
      screen.queryByRole("button", { name: "Recalculate saved sale evidence" }),
    ).toBeNull();
    expect(
      mocks.invoke.mock.calls.some(([command]) => command === "snapshot"),
    ).toBe(false);
    expect(
      mocks.invoke.mock.calls.some(
        ([command]) => command === "epack_collection",
      ),
    ).toBe(false);
    fireEvent.click(screen.getByRole("button", { name: "Historical e-Pack" }));
    expect(await screen.findByText("Synthetic Player")).toBeTruthy();
  });
  it("keeps manual pricing scoped and directs research to marketplace Collection", async () => {
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: "Manual pricing" }));
    expect(await screen.findByText("Manual inventory estimates")).toBeTruthy();
    await waitFor(() =>
      expect(mocks.invoke).toHaveBeenCalledWith("snapshot", expect.anything()),
    );
    expect(screen.getByText("MANUAL INVENTORY CARDS")).toBeTruthy();
    expect(
      (
        screen.getByRole("button", {
          name: "Recalculate saved sale evidence",
        }) as HTMLButtonElement
      ).disabled,
    ).toBe(true);
    expect(
      screen.queryByText(/Live marketplace providers are unavailable/),
    ).toBeNull();
    fireEvent.click(
      screen.getByRole("button", { name: "Open collection Buy It Now prices" }),
    );
    expect(
      await screen.findByRole("button", { name: "Import inventory" }),
    ).toBeTruthy();
    expect(screen.queryByText("MANUAL INVENTORY CARDS")).toBeNull();
  });
});
