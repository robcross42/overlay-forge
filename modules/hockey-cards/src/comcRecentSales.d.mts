import type { SaleRow } from "./ComcSalesHistory";

export const salesPageArgument: RegExp;
export const salesPagerControl: string;
export const salesPageLimit: number;
export const salesRowLimit: number;
export function parseRecentSalesPage(html: Document | DocumentFragment): {
  sales: SaleRow[];
  pager?: Element;
} | null;
export function selectedSalesPage(pager: Element): number;
export function nextSalesPageArgument(pager: Element, page: number): string | null;
export function readAllRecentSales(
  initial: Document,
  sourceUrl: string,
  checkpoint?: {
    previousHead: string | null;
    savedRows: SaleRow[];
    stopBelowCents?: number;
    stopAboveCents?: number;
    marketActivity?: {
      inactivityDays: number;
      inactivityCooldownDays: number;
      noSalesCooldownDays: number;
      minimumSales: number;
      minimumLookbackDays: number;
    };
  } | null,
  maxPages?: number,
  paceMs?: number,
): Promise<{
  sales: SaleRow[];
  pages: number;
  head?: string;
  unchanged?: boolean;
  incremental?: boolean;
  limited?: boolean;
  latestSale?: { soldOn: string; minPriceCents: number; maxPriceCents: number };
  priceDeferralReason?: "belowMinimum" | "aboveMaximum";
  salesActivity?: {
    asOf: string;
    latestSaleOn: string | null;
    noRecordedSales: boolean;
    counts: { days: number; count: number; complete: boolean }[];
  };
  activityDeferralReason?: "inactive" | "noRecordedSales" | "lowVolume";
}>;
