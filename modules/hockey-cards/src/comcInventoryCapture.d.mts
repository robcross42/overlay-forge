type Status = "forSale" | "notForSale" | "unpriced" | "readyToShip";
export type CapturedPage = {
  page: number;
  hasMore: boolean;
  rows: { itemId: string; catalogueUrl?: string; title: string; status: Status; asking: string; list: string }[];
};
export type InventoryCapture = { pages: CapturedPage[] };

export type ComcHttpAccess = {
  status: number;
  challenge: boolean;
  retryAfter: string | null;
};
export class ComcHttpError extends Error {
  constructor(response: Response, step: string);
  access: ComcHttpAccess;
  step: string;
}

export const defaultComcPagePaceMs: number;
export const inventoryManagerUrl: string;
export function parseComcHtml(markup: string): DocumentFragment;
export function visibleText(element: Element): string;
export function parseInventoryPage(html: Document | DocumentFragment, includeCatalogueLinks?: boolean): {
  captured: CapturedPage;
  context: string;
  nextTarget: string | undefined;
  pageSize: HTMLSelectElement;
} | null;
export function collectComcInventory(firstPage: Document | undefined, allowPartial: boolean, includeCatalogueLinks?: boolean, paceMs?: number): Promise<{
  messages: string[];
  capture?: InventoryCapture;
  access?: ComcHttpAccess;
  step?: string;
  readerTimeout?: boolean;
}>;
