// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { readRecentlyAddedWatch } from "./comcMarketParser.mjs";
import { readAllRecentSales, readTrialCard } from "./comcRecentSales.mjs";

const path = "/Cards/Hockey/2024-25/Upper_Deck_Series_1_-_Base/227/Young_Guns_-_Frank_Nazar/26785385";
const source = "https://www.comc.com" + path;

function detailPage({ saleBasis = "", askBasis = "", buyQuote = "", currency = "USD" } = {}) {
  document.head.innerHTML = `<meta itemprop="priceCurrency" content="${currency}">`;
  document.body.innerHTML = `
    <div id="ctl00_ContentPlaceHolder1_pnlDetails">
      <article class="cardinfo detailsview">
        <div class="listprice" title="${askBasis}"><a title="View Sales Data">$6.00</a></div>
        <a class="buyitnow" title="${buyQuote}">Buy Now</a>
        <div class="ownerdetails">Owner: <strong>Example</strong> Item: 314</div>
      </article>
    </div>
    <div>Page 1 of 1</div>
    <table id="ctl00_ContentPlaceHolder1_gvItemsSold">
      <tr><th>Date</th><th>Time (PST)</th><th>Grade &amp; Notes</th><th title="${saleBasis}">Sale Price</th><th>Transaction</th></tr>
      <tr><td>Dec 2, 2026</td><td>11:02 AM</td><td></td><td>$10.00</td><td>Fixed Price</td></tr>
      <tr><td>Dec 1, 2026</td><td>11:02 AM</td><td>PSA 10</td><td>$45.00</td><td>Auction</td></tr>
    </table>`;
}

afterEach(() => vi.unstubAllGlobals());

describe("native Quick Flip reader fixtures", () => {
  it("keeps price basis unknown when the card only shows generic prices", async () => {
    detailPage();
    const fetch = vi.fn();
    vi.stubGlobal("fetch", fetch);
    const { trialCard } = await readTrialCard(document, source, "2026-11-06");
    expect(trialCard).toMatchObject({
      salesComplete: true,
      copiesComplete: true,
      copies: [{ itemId: "314", displayedCents: 600, acquisitionCents: null, basis: null }],
      sales: [
        { soldOn: "2026-12-02", priceCents: 1000, gradeNotes: "", transaction: "Fixed Price", basis: null },
        { priceCents: 4500, gradeNotes: "PSA 10", transaction: "Auction" },
      ],
    });
    const direct = await readAllRecentSales(document, source);
    expect(direct.sales[0]).toEqual({ soldOn: "2026-12-02", priceCents: 1000, currency: "USD", itemUid: null });
    expect(fetch).not.toHaveBeenCalled();
  });

  it("carries an explicit USD acquisition quote and the labelled handling amount", async () => {
    detailPage({
      saleBasis: "Sale price including $0.50 shipping and handling",
      askBasis: "Buy price including $0.50 shipping and handling",
      buyQuote: "Buy Now for $6.00",
    });
    const { trialCard } = await readTrialCard(document, source, "2026-11-06");
    expect(trialCard.copies[0]).toMatchObject({
      acquisitionCents: 600,
      basis: { kind: "buyerFacing", handlingCents: 50 },
    });
    expect(trialCard.sales[0].basis).toEqual({ kind: "buyerFacing", handlingCents: 50 });
  });

  it("rejects non-USD sales evidence and bounds Recently Added at page five", async () => {
    detailPage({ currency: "CAD" });
    await expect(readTrialCard(document, source, "2026-11-06")).rejects.toThrow("does not confirm USD");
    document.body.innerHTML = `
      <div id="userButton">Hello, Example!</div>
      <select id="ctl00_ContentPlaceHolder1_ddSort"><option selected value="r">Recently Added</option></select>
      <div class="results"><div class="cardinfo searchresult"><div class="carddata">
        <div class="title"><a href="${source}">2024-25 Upper Deck Series 1 - [Base] #227</a></div>
        <div class="description">Young Guns - Frank Nazar</div>
        <div class="listprice"><a title="View Sales Data">$6.00</a></div>
      </div></div></div>`;
    const result = readRecentlyAddedWatch(document, new URL("https://www.comc.com/Cards/Hockey,sr,p5"), 5, true);
    expect(result).toMatchObject({ next: false, capture: { cards: [{ sourceUrl: source, format: "fixedPrice" }] } });
  });
});
