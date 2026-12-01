// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import { readRecentlyAddedMarket } from "./comcMarketCapture";

const cardPath = "/Cards/Hockey/2025-26/Example_Set/4/Example_Skater/99000001";
const promoPath = "/Promotions/eBay_Auction/Hockey/Example/42";

function listing(href: string) {
  return '<div class="cardinfo searchresult"><div class="carddata">' +
    '<div class="title"><a href="' + href + '">Example Skater</a></div>' +
    '<div class="description">2025-26 Example Set #4</div>' +
    '<div class="listprice"><span class="qty">12 from</span>' +
    '<a title="View Sales Data">$9.50</a></div></div></div>';
}

function page(...rows: string[]) {
  return new DOMParser().parseFromString(
    '<select id="ctl00_ContentPlaceHolder1_ddSort"><option value="r">Recently Added</option></select>' +
      '<div class="results">' + rows.join("") + '</div>',
    "text/html",
  );
}

describe("COMC Recently Added capture", () => {
  it("skips embedded COMC eBay promotions while preserving card data", () => {
    expect(readRecentlyAddedMarket(page(listing(promoPath), listing(cardPath))).cards).toEqual([{
      title: "Example Skater · 2025-26 Example Set #4",
      sourceUrl: "https://www.comc.com" + cardPath,
      copiesForSale: 12,
      askingCents: 950,
      format: "fixedPrice",
    }]);
  });

  it("rejects an unfamiliar row or an off-origin lookalike promotion", () => {
    for (const invalid of ["/Cards/Hockey/unfamiliar", "https://example.test" + promoPath]) {
      expect(() => readRecentlyAddedMarket(page(listing(cardPath), listing(invalid))))
        .toThrow("COMC changed the market card layout.");
    }
  });

  it("rejects a page containing only promotions", () => {
    expect(() => readRecentlyAddedMarket(page(listing(promoPath))))
      .toThrow("COMC did not return any hockey cards.");
  });
});
