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
export function readAllRecentSales(initial: Document | undefined, sourceUrl: string): Promise<{
  sales: SaleRow[];
  pages: number;
}>;
