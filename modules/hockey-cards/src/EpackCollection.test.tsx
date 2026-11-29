// @vitest-environment jsdom
import React from "react";
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { EpackCollection, type CollectionCard } from "./EpackCollection";
const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  isTauri: () => true,
  listeners: new Map<
    string,
    (event: { payload: Record<string, unknown> }) => void
  >(),
}));
vi.mock("@tauri-apps/api/core", () => mocks);
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(
    async (
      name: string,
      callback: (event: { payload: Record<string, unknown> }) => void,
    ) => {
      mocks.listeners.set(name, callback);
      return () => mocks.listeners.delete(name);
    },
  ),
}));
const card = {
  template_id: "a",
  display_name: "Synthetic Player",
  display_details: "2026 Synthetic Hockey",
  player_name: "Synthetic Player",
  insert_name: "Base",
  card_number: "10",
  owned: 3,
  front_image_url: "https://img.comc.com/upperdeck/a.jpg",
  back_image_url: "https://img.comc.com/upperdeck-back/a.jpg",
  pricing: {
    fixed: [],
    auction: [],
    sold: [],
    fixed_at: null,
    auction_at: null,
  },
} satisfies CollectionCard;
const snapshot = {
  account_key: "fixture-key",
  total_owned: 1,
  last_sync: "2026-09-08",
  cards: [card],
};
const research = {
  query: "2026 Synthetic Hockey Synthetic Player Base 10",
  fixed: null,
  auction: null,
  sold: [],
  fixed_range: [],
  auction_range: [],
  sold_range: [],
  comc_link: null,
  sold_search_url: "https://www.ebay.com/sch/i.html",
  sold_status: "no_saved_evidence",
};
async function defaultInvoke(command: string) {
  switch (command) {
    case "research_collection":
      return snapshot;
    case "research_detail":
      return research;
    case "comc_snapshot":
      return { products: [] };
    case "market_status":
      return { ebay_configured: false };
    case "export_search_list":
      return "C:\\Downloads\\searches.txt";
    case "epack_auth_status":
      return { authenticated: true };
    case "epack_collection_image":
      return { data_url: "data:image/jpeg;base64,/9j/" };
    case "epack_collection_sync":
      mocks.listeners.get("epack-collection-progress")?.({
        payload: { status: "complete", templates: 1 },
      });
      return {
        status: "complete",
        pages_fetched: 2,
        templates: 1,
        inserted: 1,
        updated: 0,
      };
    case "epack_cache_collection_images":
      mocks.listeners.get("epack-image-progress")?.({
        payload: { status: "complete", processed: 2, total: 2 },
      });
      return { status: "complete", processed: 2, total: 2, errors: 1 };
    default:
      throw new Error(`Unexpected command: ${command}`);
  }
}
const originalShow = Object.getOwnPropertyDescriptor(
  HTMLDialogElement.prototype,
  "showModal",
);
const originalClose = Object.getOwnPropertyDescriptor(
  HTMLDialogElement.prototype,
  "close",
);
beforeEach(() => {
  mocks.listeners.clear();
  mocks.invoke.mockReset().mockImplementation(defaultInvoke);
  Object.defineProperty(HTMLDialogElement.prototype, "showModal", {
    configurable: true,
    value: vi.fn(function (this: HTMLDialogElement) {
      this.open = true;
    }),
  });
  Object.defineProperty(HTMLDialogElement.prototype, "close", {
    configurable: true,
    value: vi.fn(function (this: HTMLDialogElement) {
      this.open = false;
    }),
  });
});
afterEach(() => {
  cleanup();
  if (originalShow)
    Object.defineProperty(
      HTMLDialogElement.prototype,
      "showModal",
      originalShow,
    );
  else Reflect.deleteProperty(HTMLDialogElement.prototype, "showModal");
  if (originalClose)
    Object.defineProperty(HTMLDialogElement.prototype, "close", originalClose);
  else Reflect.deleteProperty(HTMLDialogElement.prototype, "close");
});
describe("e-Pack collection", () => {
  it("opens cached images in a viewer, flips and restores focus without a new request on open", async () => {
    render(<EpackCollection onSignIn={() => {}} />);
    fireEvent.click(
      await screen.findByRole("button", { name: "Synthetic Player" }),
    );
    const detail = await screen.findByRole("dialog", {
      name: "Synthetic Player",
    });
    await within(detail).findByAltText("Synthetic Player · front");
    const trigger = within(detail).getByRole("button", {
      name: "Open Synthetic Player front",
    });
    const before = mocks.invoke.mock.calls.length;
    trigger.focus();
    fireEvent.click(trigger);
    const viewer = await screen.findByRole("dialog", {
      name: "Synthetic Player image viewer",
    });
    expect(HTMLDialogElement.prototype.showModal).toHaveBeenCalledTimes(2);
    expect(
      within(viewer).getByAltText("Synthetic Player — front enlarged"),
    ).toBeTruthy();
    expect(mocks.invoke.mock.calls.length).toBe(before);
    fireEvent.click(within(viewer).getByRole("button", { name: "Zoom in" }));
    expect(within(viewer).getByLabelText("Image zoom").textContent).toBe(
      "150%",
    );
    fireEvent.click(within(viewer).getByRole("button", { name: "Show back" }));
    expect(
      await within(viewer).findByAltText("Synthetic Player — back enlarged"),
    ).toBeTruthy();
    expect(within(viewer).getByLabelText("Image zoom").textContent).toBe(
      "100%",
    );
    expect(mocks.invoke).toHaveBeenCalledWith("epack_collection_image", {
      account: "fixture-key",
      template: "a",
      side: "back",
    });
    fireEvent.keyDown(viewer, { key: "Escape" });
    expect(
      screen.queryByRole("dialog", { name: "Synthetic Player image viewer" }),
    ).toBeNull();
    expect(document.activeElement).toBe(trigger);
    expect(screen.getByRole("dialog", { name: "Synthetic Player" })).toBe(
      detail,
    );
    fireEvent.click(trigger);
    fireEvent.click(
      await screen.findByRole("dialog", {
        name: "Synthetic Player image viewer",
      }),
    );
    expect(
      screen.queryByRole("dialog", { name: "Synthetic Player image viewer" }),
    ).toBeNull();
    expect(document.activeElement).toBe(trigger);
  });
  it("refreshes the full account even with a collection filter", async () => {
    mocks.invoke.mockImplementation(async (command) => {
      if (command === "market_status") return { ebay_configured: true };
      if (command === "research_scan")
        return { processed: 10, total: 10, cancelled: false };
      if (command === "research_collection")
        return { ...snapshot, total_owned: 10 };
      return defaultInvoke(command);
    });
    render(<EpackCollection onSignIn={() => {}} />);
    await screen.findByRole("button", { name: "Synthetic Player" });
    fireEvent.change(screen.getByLabelText("Search collection"), {
      target: { value: "Allure" },
    });
    await waitFor(() =>
      expect(mocks.invoke).toHaveBeenCalledWith("research_collection", {
        query: "Allure",
      }),
    );
    fireEvent.click(screen.getByRole("button", { name: "Refresh all (10)" }));
    await waitFor(() =>
      expect(mocks.invoke).toHaveBeenCalledWith("research_scan", {
        account: "fixture-key",
        templates: null,
      }),
    );
    expect(await screen.findByText("Pricing refresh complete.")).toBeTruthy();
    expect(screen.getByText("Pricing: 10/10 cards")).toBeTruthy();
    expect(
      mocks.invoke.mock.calls.some(([command]) => command === "market_scan"),
    ).toBe(false);
  });
  it("imports saved prices and refreshes research details opened by clicking a card", async () => {
    let imported = false;
    mocks.invoke.mockImplementation(async (command) => {
      if (command === "market_import_saved") {
        imported = true;
        return { updated: 1, skipped: 0 };
      }
      if (command === "research_detail" && imported)
        return {
          ...research,
          fixed: {
            query: research.query,
            observed_at: "2026-09-08",
            total: 1,
            offers: [
              {
                id: "123",
                title: "Synthetic listing",
                amount: 1234,
                currency: "USD",
                url: "https://www.ebay.com/itm/123",
                included: true,
                reviewed: true,
                match_status: "matched",
                match_reason: "Confirmed exact variant",
                captured_on: "2026-01-02",
                shipping: 0,
              },
            ],
          },
          fixed_range: [{ currency: "USD", min: 1234, max: 1234, count: 1 }],
        };
      return defaultInvoke(command);
    });
    render(<EpackCollection onSignIn={() => {}} />);
    fireEvent.click(
      await screen.findByRole("button", { name: "Synthetic Player" }),
    );
    const detail = await screen.findByRole("dialog", {
      name: "Synthetic Player",
    });
    expect(await within(detail).findAllByText("No saved scan.")).toHaveLength(
      2,
    );
    fireEvent.click(
      within(detail).getByRole("button", { name: "Refresh this card" }),
    );
    const importer = await screen.findByRole("dialog", {
      name: "Import saved Buy It Now listings",
    });
    fireEvent.change(within(importer).getByLabelText("Or paste CSV"), {
      target: { value: "synthetic CSV" },
    });
    fireEvent.click(
      within(importer).getByRole("button", { name: "Import saved prices" }),
    );
    expect(await screen.findByText("Imported 1 cards")).toBeTruthy();
    expect(mocks.invoke).toHaveBeenCalledWith("market_import_saved", {
      account: "fixture-key",
      text: "synthetic CSV",
    });
    expect(await within(detail).findByText("Synthetic listing")).toBeTruthy();
    expect(within(detail).getAllByText("USD 12.34")).toHaveLength(2);
    expect(within(detail).getByText(/2026-09-08 UTC/)).toBeTruthy();
    expect(within(detail).getByText("Your review")).toBeTruthy();
    expect(
      screen.queryByRole("dialog", {
        name: "Import saved Buy It Now listings",
      }),
    ).toBeNull();
    expect(screen.getByRole("dialog", { name: "Synthetic Player" })).toBe(
      detail,
    );
  });
  it("exports the active filter across pages while free API setup is unavailable", async () => {
    render(<EpackCollection onSignIn={() => {}} />);
    await screen.findByRole("button", { name: "Synthetic Player" });
    fireEvent.change(screen.getByLabelText("Search collection"), {
      target: { value: "Allure" },
    });
    fireEvent.click(screen.getByText("More"));
    fireEvent.click(screen.getByRole("button", { name: "Export search list" }));
    await waitFor(() =>
      expect(mocks.invoke).toHaveBeenCalledWith("export_search_list", {
        account: "fixture-key",
        query: "Allure",
      }),
    );
    expect(await screen.findByText(/Saved:/)).toBeTruthy();
    const refresh = screen.getByRole("button", {
      name: "Refresh all (1)",
    }) as HTMLButtonElement;
    expect(refresh.disabled).toBe(false);
    fireEvent.click(refresh);
    expect(
      await screen.findByRole("dialog", {
        name: "Import saved Buy It Now listings",
      }),
    ).toBeTruthy();
    expect(
      mocks.invoke.mock.calls.some(
        ([command]) => command === "research_scan" || command === "market_scan",
      ),
    ).toBe(false);
  });
  it("displays stored metadata and flips using stored image references without a collection request", async () => {
    render(<EpackCollection onSignIn={() => {}} />);
    await screen.findByRole("button", { name: "Synthetic Player" });
    expect(screen.getByText("1 card types · 3 copies")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Cards" }));
    expect(await screen.findByAltText("Synthetic Player · front")).toBeTruthy();
    const before = mocks.invoke.mock.calls.filter(
      ([name]) => name === "research_collection",
    ).length;
    fireEvent.click(
      screen.getByRole("button", { name: "Flip Synthetic Player" }),
    );
    expect(await screen.findByAltText("Synthetic Player · back")).toBeTruthy();
    expect(mocks.invoke).toHaveBeenCalledWith("epack_collection_image", {
      account: "fixture-key",
      template: "a",
      side: "back",
    });
    expect(
      mocks.invoke.mock.calls.filter(([name]) => name === "research_collection")
        .length,
    ).toBe(before);
    expect(
      mocks.invoke.mock.calls.some(
        ([name]) => name === "epack_collection_sync",
      ),
    ).toBe(false);
  });
  it("syncs metadata separately from optional image downloads", async () => {
    render(<EpackCollection onSignIn={() => {}} />);
    await screen.findByRole("button", { name: "Synthetic Player" });
    fireEvent.click(screen.getByRole("button", { name: "Sync collection" }));
    await waitFor(() =>
      expect(mocks.invoke).toHaveBeenCalledWith(
        "epack_collection_sync",
        undefined,
      ),
    );
    expect(await screen.findByText("complete · 1 templates")).toBeTruthy();
    expect(
      mocks.invoke.mock.calls.some(
        ([name]) => name === "epack_cache_collection_images",
      ),
    ).toBe(false);
    fireEvent.click(screen.getByText("More"));
    fireEvent.click(screen.getByRole("button", { name: "Download images" }));
    expect(await screen.findByText("Images: complete · 2/2")).toBeTruthy();
    expect(mocks.invoke).toHaveBeenCalledWith("epack_cache_collection_images", {
      account: "fixture-key",
    });
    expect(screen.getByText("1 card types · 3 copies")).toBeTruthy();
    await waitFor(() =>
      expect(
        mocks.invoke.mock.calls.filter(
          ([name]) => name === "research_collection",
        ).length,
      ).toBeGreaterThan(1),
    );
  });
  it("keeps metadata visible when sync and image requests fail", async () => {
    mocks.invoke.mockImplementation(async (command) => {
      if (
        command === "epack_collection_image" ||
        command === "epack_collection_sync"
      )
        throw new Error("Session expired");
      return defaultInvoke(command);
    });
    render(<EpackCollection onSignIn={() => {}} />);
    await screen.findByRole("button", { name: "Synthetic Player" });
    fireEvent.click(screen.getByRole("button", { name: "Cards" }));
    expect(await screen.findByText("Image unavailable")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Sync collection" }));
    expect((await screen.findByRole("alert")).textContent).toContain(
      "Session expired",
    );
    expect(screen.getByText("1 card types · 3 copies")).toBeTruthy();
    expect(
      (
        screen.getByRole("button", {
          name: "Sync collection",
        }) as HTMLButtonElement
      ).disabled,
    ).toBe(false);
  });
  it("requires sign-in for synchronization but permits browsing saved cards", async () => {
    mocks.invoke.mockImplementation(async (command) =>
      command === "epack_auth_status"
        ? { authenticated: false }
        : defaultInvoke(command),
    );
    const login = vi.fn();
    render(<EpackCollection onSignIn={login} />);
    await screen.findByRole("button", { name: "Synthetic Player" });
    expect(screen.getByText("1 card types · 3 copies")).toBeTruthy();
    expect(
      screen.queryByRole("button", { name: "Sync collection" }),
    ).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Sign in to e-Pack" }));
    expect(login).toHaveBeenCalledOnce();
    expect(
      mocks.invoke.mock.calls.some(
        ([name]) => name === "epack_collection_sync",
      ),
    ).toBe(false);
  });
});
