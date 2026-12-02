// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import { readRecentlyAddedMarket, readRecentlyAddedWatch } from "./comcMarketCapture";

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

describe("COMC numbered rookie watch", () => {
  const url = new URL("https://www.comc.com/Cards/Hockey,sr,_RC_SN");

  it("requires an exact page URL and a matching next-page link", () => {
    const document = page(listing(cardPath));
    document.body.insertAdjacentHTML("beforeend", '<strong id="userButton">Hello, Collector!</strong>');
    expect(readRecentlyAddedWatch(document, url, 2))
      .toEqual({ error: "COMC did not return the requested watch page." });
    expect(readRecentlyAddedWatch(document, url, 1))
      .toEqual({ error: "COMC did not show a link to the next watch page." });
    document.body.insertAdjacentHTML("beforeend",
      '<a href="https://www.comc.com/Cards/Hockey,sr,_RC_SN,p2">2</a>');
    expect(readRecentlyAddedWatch(document, url, 1)).toMatchObject({
      next: true,
      capture: { cards: [{ sourceUrl: "https://www.comc.com" + cardPath }] },
    });
  });

  it("distinguishes an explicit sign-in link from an unreadable page", () => {
    const document = page(listing(cardPath));
    expect(readRecentlyAddedWatch(document, url, 1))
      .toEqual({ error: "COMC sign-in could not be verified." });
    document.body.insertAdjacentHTML("beforeend", '<a href="https://signin.comc.com/">Sign In</a>');
    expect(readRecentlyAddedWatch(document, url, 1)).toEqual({ needsSignIn: true });
  });
});
