// @vitest-environment jsdom
import React from "react";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { MarketResearch } from "./MarketResearch";
vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(async () => ({
    query: "2023 Allure Player Red",
    result: {
      query: "2023 Allure Player Base",
      observed_at: "2026-09-08 12:00:00",
      total: 140,
      sample_limit: 50,
      offers: [
        {
          id: "a",
          title: "Synthetic Player PSA 10 lot",
          amount: 1234,
          currency: "USD",
          url: "https://www.ebay.com/itm/123",
        },
      ],
    },
  })),
}));
afterEach(cleanup);
it("keeps candidate prices collapsed and identifies stale identity and lack of sold evidence", async () => {
  const { container } = render(
    <MarketResearch account="fixture" template="card" />,
  );
  expect(screen.queryByText(/12.34/)).toBeNull();
  const details = container.querySelector("details")!;
  details.open = true;
  fireEvent(details, new Event("toggle"));
  expect(await screen.findByText(/USD 12.34/)).toBeTruthy();
  expect(screen.getByText("No verified sold-price estimate.")).toBeTruthy();
  expect(screen.getByText(/Card details changed/)).toBeTruthy();
  expect(screen.getByText(/up to 50 of 140/)).toBeTruthy();
});
