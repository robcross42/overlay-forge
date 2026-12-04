type Status = "forSale" | "notForSale" | "unpriced" | "readyToShip";
export type CapturedPage = {
  page: number;
  hasMore: boolean;
  rows: { itemId: string; title: string; status: Status; asking: string; list: string }[];
};
export type InventoryCapture = { pages: CapturedPage[] };

export const inventoryManagerUrl: string;
export function parseComcHtml(markup: string): DocumentFragment;
export function visibleText(element: Element): string;
export function parseInventoryPage(html: Document | DocumentFragment): {
  captured: CapturedPage;
  context: string;
  nextTarget: string | undefined;
  pageSize: HTMLSelectElement;
} | null;
export function collectComcInventory(firstPage: Document | undefined, allowPartial: boolean): Promise<{
  messages: string[];
  capture?: InventoryCapture;
}>;
