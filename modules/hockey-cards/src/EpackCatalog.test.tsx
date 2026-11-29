// @vitest-environment jsdom
import React from "react";
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { EpackCatalog } from "./EpackCatalog";
import { type ProductSummary } from "./ProductValue";
const basePull: ProductSummary["pulls"][number] = {
  label: "Base",
  group: "Other chases",
  numerator: 1,
  denominator: 4,
  scope: "pack",
  scope_source: "Odds per pack:",
  guaranteed_quantity: null,
  print_run: null,
  raw_text: "Base (1:4)",
  transferable_confirmed: false,
};
const summary = (
  pulls: ProductSummary["pulls"] = [],
  official_text: string[] = [],
): ProductSummary => ({
  cards_per_pack: null,
  transferable_per_pack: null,
  fractional_per_pack: null,
  packs_per_box: null,
  boxes_per_case: null,
  packs_per_case: null,
  pros: [],
  cons: [],
  bonus: [],
  official_text,
  options: [],
  pulls,
  sources: [],
});
const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  isTauri: vi.fn(() => true),
}));
vi.mock("@tauri-apps/api/core", () => mocks);
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
}));
const catalog = {
  products: [
    {
      product_id: "fixture-product",
      title: "Synthetic Hockey",
      available: true,
      last_observed: "2026-09-07",
      prices: [
        {
          item_id: "pack",
          item_type: "PACK",
          amount: 1499,
          currency: "USD",
          currency_source: "fixture",
          availability: { IsInStock: true, QuantityAvailable: 1 },
        },
      ],
      odds_status: "review",
    },
  ],
  runs: [],
  errors: [],
};
const progress = {
  discovered: 1,
  processed: 1,
  fetched: 1,
  cached: 0,
  odds_parsed: 0,
  odds_review: 1,
  odds_text: 2,
  missing_odds: 0,
  errors: 0,
  status: "complete",
};
beforeEach(() => {
  HTMLElement.prototype.scrollIntoView = vi.fn();
  mocks.isTauri.mockReturnValue(true);
  mocks.invoke
    .mockReset()
    .mockImplementation(async (command: string) =>
      command === "epack_sync" ? progress : catalog,
    );
});
afterEach(cleanup);
describe("e-Pack catalog", () => {
  it("shows pending feedback, brings details into view and returns focus on close", async () => {
    let resolveDetail!: (value: unknown) => void;
    mocks.invoke.mockImplementation((command) =>
      command === "epack_product"
        ? new Promise((resolve) => {
            resolveDetail = resolve;
          })
        : Promise.resolve(catalog),
    );
    render(<EpackCatalog />);
    const button = await screen.findByRole("button", {
      name: "Details & odds",
    });
    fireEvent.click(button);
    expect(screen.getByRole("status").textContent).toContain("Loading details");
    await act(async () =>
      resolveDetail({
        product_id: "fixture-product",
        title: "Synthetic Hockey",
        description: "Fixture",
        odds: [],
        price_history: [],
      }),
    );
    const panel = screen.getByRole("region", { name: "Synthetic Hockey" });
    expect(document.activeElement).toBe(panel);
    expect(panel.scrollIntoView).toHaveBeenCalledWith({ block: "start" });
    expect(screen.queryByRole("status")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Close product" }));
    expect(document.activeElement).toBe(button);
    expect(
      screen.queryByRole("region", { name: "Synthetic Hockey" }),
    ).toBeNull();
  });
  it("shows detail failures beside the clicked button and allows retry", async () => {
    mocks.invoke.mockImplementation(async (command) => {
      if (command === "epack_product") throw new Error("Snapshot unavailable");
      return catalog;
    });
    render(<EpackCatalog />);
    const button = await screen.findByRole("button", {
      name: "Details & odds",
    });
    fireEvent.click(button);
    const error = await screen.findByRole("alert");
    expect(error.textContent).toContain("Snapshot unavailable");
    expect(error.closest("td")).toBe(button.closest("td"));
    expect((button as HTMLButtonElement).disabled).toBe(false);
  });
  it("keeps the latest selection when earlier details arrive late", async () => {
    const pending: Record<string, (value: unknown) => void> = {};
    mocks.invoke.mockImplementation((command, args) =>
      command === "epack_product"
        ? new Promise((resolve) => {
            pending[args.id] = resolve;
          })
        : Promise.resolve({
            ...catalog,
            products: [
              ...catalog.products,
              {
                ...catalog.products[0],
                product_id: "second",
                title: "Second Hockey",
              },
            ],
          }),
    );
    render(<EpackCatalog />);
    const buttons = await screen.findAllByRole("button", {
      name: "Details & odds",
    });
    fireEvent.click(buttons[0]);
    fireEvent.click(buttons[1]);
    await act(async () =>
      pending.second({
        product_id: "second",
        title: "Second Hockey",
        description: "Fixture",
        odds: [],
        price_history: [],
      }),
    );
    await act(async () =>
      pending["fixture-product"]({
        product_id: "fixture-product",
        title: "Synthetic Hockey",
        description: "Fixture",
        odds: [],
        price_history: [],
      }),
    );
    expect(screen.getByRole("region", { name: "Second Hockey" })).toBeTruthy();
    expect(
      screen.queryByRole("region", { name: "Synthetic Hockey" }),
    ).toBeNull();
  });
  it("syncs through Rust and shows currency and progress", async () => {
    render(<EpackCatalog />);
    const product = await screen.findByRole("button", {
      name: "Synthetic Hockey",
    });
    const row = product.closest("tr")!;
    const pack = within(row).getAllByRole("cell")[1];
    expect(pack.textContent).toContain("14.99 USD");
    expect(within(pack).getByText("Available")).toBeTruthy();
    expect(within(row).getAllByRole("cell")[2].textContent).toBe("Unavailable");
    fireEvent.click(
      screen.getByRole("button", { name: "Sync Upper Deck Products" }),
    );
    await waitFor(() =>
      expect(mocks.invoke).toHaveBeenCalledWith("epack_sync", {
        mode: "stale",
        id: null,
      }),
    );
    expect((await screen.findByRole("status")).textContent).toContain(
      "Fetched 1",
    );
    expect(screen.getByRole("status").textContent).not.toMatch(
      /review|parsed|source text/i,
    );
    expect(screen.queryByText("Needs review")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Refresh product" }));
    await waitFor(() =>
      expect(mocks.invoke).toHaveBeenCalledWith("epack_sync", {
        mode: "individual",
        id: "fixture-product",
      }),
    );
  });
  it("displays hostile provider markup as text", async () => {
    const html =
      '<img src=x onerror="window.hacked=true"><script>window.hacked=true</script>';
    mocks.invoke.mockImplementation(async (command: string) =>
      command === "epack_product"
        ? {
            product_id: "fixture-product",
            title: "Synthetic Hockey",
            description: "Fixture",
            summary: summary([
              { ...basePull, label: html, raw_text: html, denominator: 8 },
            ]),
            odds: [
              {
                raw_content: html,
                normalized_text: "Fixture",
                parser_version: 1,
                parse_status: "review",
                entries: [
                  {
                    category: html,
                    raw_text: html,
                    numerator: 1,
                    denominator: 8,
                    odds_scope: "pack",
                  },
                ],
              },
            ],
            price_history: [],
          }
        : catalog,
    );
    const { container } = render(<EpackCatalog />);
    fireEvent.click(
      await screen.findByRole("button", { name: "Details & odds" }),
    );
    const panel = await screen.findByRole("region", {
      name: "Synthetic Hockey",
    });
    expect(within(panel).getAllByText(html).length).toBeGreaterThan(0);
    expect(container.querySelector("img, script")).toBeNull();
    expect((window as Window & { hacked?: boolean }).hacked).toBeUndefined();
  });
  it("shows failures and releases refresh controls", async () => {
    mocks.invoke.mockImplementation(async (command: string) => {
      if (command === "epack_sync") throw new Error("Access denied");
      return catalog;
    });
    render(<EpackCatalog />);
    fireEvent.click(screen.getByRole("button", { name: "Force full refresh" }));
    expect((await screen.findByRole("alert")).textContent).toContain(
      "Access denied",
    );
    expect(
      (
        screen.getByRole("button", {
          name: "Force full refresh",
        }) as HTMLButtonElement
      ).disabled,
    ).toBe(false);
  });
  it("shows published ratios with their actual scopes and keeps numbered rarity separate from odds", async () => {
    const entry = {
      category: "Base",
      numerator: 1,
      denominator: 4,
      odds_scope: "pack",
      scope_source: "Odds per pack:",
      guaranteed_quantity: null,
      print_run: null,
      raw_text: "Base (1:4)",
      parse_status: "parsed",
    };
    const note = "Copyright fixture; all rights reserved.";
    mocks.invoke.mockImplementation(async (command) =>
      command === "epack_product"
        ? {
            product_id: "fixture-product",
            title: "Synthetic Hockey",
            description: "Unwanted description",
            summary: summary(
              [
                basePull,
                {
                  ...basePull,
                  label: "Box insert",
                  scope: "box",
                  denominator: 12,
                  raw_text: "Box insert (1:12)",
                },
                {
                  ...basePull,
                  label: "Case insert",
                  scope: "case",
                  denominator: 24,
                  raw_text: "Case insert (1:24)",
                },
                {
                  ...basePull,
                  label: "Unscoped insert",
                  scope: "unknown",
                  scope_source: null,
                  denominator: 1009,
                  raw_text: "Unscoped insert (1:1009)",
                },
                {
                  ...basePull,
                  label: "Numbered only",
                  numerator: null,
                  denominator: null,
                  print_run: 99,
                  scope: "unknown",
                  scope_source: null,
                  raw_text: "Numbered only /99",
                },
              ],
              [note],
            ),
            price_history: [
              {
                item_type: "BOX",
                amount: 99900,
                currency: "USD",
                observed_at: "2026-09-08",
                snapshot_id: 1,
              },
            ],
            odds: [
              {
                parser_version: 2,
                parse_status: "parsed",
                raw_content: "fixture",
                normalized_text: "fixture",
                entries: [
                  entry,
                  {
                    ...entry,
                    category: "Box insert",
                    odds_scope: "box",
                    denominator: 12,
                  },
                  {
                    ...entry,
                    category: "Case insert",
                    odds_scope: "case",
                    denominator: 24,
                  },
                  {
                    ...entry,
                    category: "Unscoped insert",
                    odds_scope: "unknown",
                    denominator: 1009,
                  },
                  {
                    ...entry,
                    category: "Numbered only",
                    numerator: null,
                    denominator: null,
                    print_run: 99,
                  },
                  {
                    ...entry,
                    numerator: null,
                    denominator: null,
                    scope_source: null,
                    raw_text: note,
                    parse_status: "non_odds",
                  },
                ],
              },
            ],
          }
        : catalog,
    );
    const { container } = render(<EpackCatalog />);
    fireEvent.click(
      await screen.findByRole("button", { name: "Details & odds" }),
    );
    const panel = await screen.findByRole("region", {
      name: "Synthetic Hockey",
    });
    const disclosure = within(panel)
      .getByText("Detailed official odds and sources (5 statements)")
      .closest("details")!;
    fireEvent.click(
      within(disclosure).getByText(
        "Detailed official odds and sources (5 statements)",
      ),
    );
    const table = within(disclosure).getByRole("table");
    expect(
      within(table)
        .getAllByRole("columnheader")
        .map((h) => h.textContent),
    ).toEqual([
      "Subset / insert",
      "Published ratio",
      "Scope",
      "Physical evidence",
      "Source statement",
    ]);
    expect(
      within(table)
        .getAllByRole("row")
        .map((r) => r.textContent),
    ).toEqual([
      "Subset / insertPublished ratioScopePhysical evidenceSource statement",
      "Base1:4packUnresolvedBase (1:4)",
      "Box insert1:12boxUnresolvedBox insert (1:12)",
      "Case insert1:24caseUnresolvedCase insert (1:24)",
      "Unscoped insert1:1009unknownUnresolvedUnscoped insert (1:1009)",
      "Numbered onlyNumbered to 99; odds unknownunknownUnresolvedNumbered only /99",
    ]);
    for (const text of ["Parser", "999", "price history"]) {
      expect(panel.textContent).not.toContain(text);
    }
    expect(container.querySelector("pre")).toBeNull();
    expect(within(panel).getByText("Unwanted description")).toBeTruthy();
    expect(
      within(panel).getByText(
        /Unknown scope and numbered print runs have no inferred pull cost/,
      ),
    ).toBeTruthy();
    fireEvent.click(
      within(disclosure).getByText("Complete official odds text and notices"),
    );
    expect(within(disclosure).getByText(note)).toBeTruthy();
  });
  it("shows a clear empty state when metadata has no pull ratios", async () => {
    mocks.invoke.mockImplementation(async (command) =>
      command === "epack_product"
        ? {
            product_id: "fixture-product",
            title: "Synthetic Hockey",
            summary: summary([
              {
                ...basePull,
                label: "Numbered",
                numerator: null,
                denominator: null,
                print_run: 99,
                scope: "unknown",
                scope_source: null,
                raw_text: "Numbered /99",
              },
            ]),
            odds: [
              {
                entries: [
                  {
                    category: "Numbered",
                    numerator: null,
                    denominator: null,
                    print_run: 99,
                  },
                ],
              },
            ],
          }
        : catalog,
    );
    render(<EpackCatalog />);
    fireEvent.click(
      await screen.findByRole("button", { name: "Details & odds" }),
    );
    expect(
      await screen.findByText(
        "No scoped pull ratios are saved for this product.",
      ),
    ).toBeTruthy();
    expect(screen.queryByText(/Numbered: 1:/)).toBeNull();
    fireEvent.click(
      screen.getByText("Detailed official odds and sources (1 statements)"),
    );
    expect(screen.getByText("Numbered to 99; odds unknown")).toBeTruthy();
  });
});
