import type { MarketPage } from "./ComcMarket";

export const comcRecentlyAddedHockey: string;
export function comcSalesUrl(url: URL): string | null;

export type RecentMarketCapture = Pick<MarketPage, "capturedAt" | "cards">;
export function readRecentlyAddedMarket(page: Document): RecentMarketCapture;

type WatchPage =
  | { capture: RecentMarketCapture; next: boolean }
  | { needsSignIn: true }
  | { error: string };
export function readRecentlyAddedWatch(page: Document, url: Location | URL, pageNumber: number): WatchPage;
