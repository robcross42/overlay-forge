import { comcSalesUrl } from "./comcCapture";
import type { MarketPage } from "./ComcMarket";

export const comcRecentlyAddedHockey = "https://www.comc.com/Cards/Hockey,sr";
export type RecentMarketCapture = Pick<MarketPage, "capturedAt" | "cards">;

export function readRecentlyAddedMarket(page: Document): RecentMarketCapture {
  const sort = page.querySelector<HTMLSelectElement>(
    "#ctl00_ContentPlaceHolder1_ddSort",
  );
  if (sort?.value !== "r")
    throw new Error("COMC did not show Recently Added hockey cards.");

  const results = page.querySelectorAll<HTMLDivElement>(
    ".results .cardinfo.searchresult",
  );
  if (!results.length || results.length > 500) {
    throw new Error("COMC did not return a readable hockey result page.");
  }
  const text = (node?: Element | null) =>
    (node?.textContent ?? "").replace(/\s+/g, " ").trim();
  const cards: RecentMarketCapture["cards"] = [];
  const seen = new Set<string>();
  for (const result of results) {
    const link = result.querySelector<HTMLAnchorElement>(
      ".carddata .title a[href]",
    );
    const href = link?.getAttribute("href");
    const url = href ? new URL(href, comcRecentlyAddedHockey) : null;
    // COMC inserts same-origin promotion tiles into the normal result grid.
    if (url?.origin === "https://www.comc.com" &&
      (url.pathname === "/Promotions/eBay_Auction" ||
        url.pathname.startsWith("/Promotions/eBay_Auction/"))) {
      continue;
    }
    const sourceUrl = url ? comcSalesUrl(url) : null;
    const title = text(link);
    if (!sourceUrl || !title)
      throw new Error("COMC changed the market card layout.");
    if (seen.has(sourceUrl)) continue;
    seen.add(sourceUrl);
    const description = text(result.querySelector(".carddata .description"));
    const price = result.querySelector(".carddata .listprice");
    const priceLabel = text(price?.querySelector('a[title="View Sales Data"]'));
    const amount = /^\$(\d{1,3}(?:,\d{3})+|\d+)\.(\d{2})$/.exec(priceLabel);
    if (/(?:\bCAD\b|\bEUR\b|C\$|€)/.test(text(price))) {
      throw new Error("Switch COMC pricing to USD before refreshing.");
    }
    const copies = /^(\d{1,3}(?:,\d{3})+|\d+)\s+from\b/i.exec(
      text(price?.querySelector(".qty")),
    );
    const auction =
      result.matches(".auctionItem, .auction") ||
      Boolean(
        result.querySelector(".auctionItem, .auctionprice, .currentBid"),
      ) ||
      /\b(?:current bid|starting bid|place bid|bid now)\b/i.test(text(price));
    cards.push({
      title: description ? title + " · " + description : title,
      sourceUrl,
      copiesForSale: copies ? Number(copies[1].replace(/,/g, "")) : null,
      askingCents: amount
        ? Number(amount[1].replace(/,/g, "")) * 100 + Number(amount[2])
        : null,
      format: auction ? "auction" : amount ? "fixedPrice" : "unknown",
    });
  }
  if (!cards.length) throw new Error("COMC did not return any hockey cards.");
  return { capturedAt: new Date().toISOString(), cards };
}
