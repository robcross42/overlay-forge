// The native webview evaluates these declarations before the trailing module export.
const origin = "https://www.comc.com";
const catalogPath = /^\/Cards\/Hockey\/(?:[^/]+\/){4}\d{1,32}$/;

function comcSalesUrl(url) {
  if (url.origin !== origin || url.username || url.password) return null;
  if (catalogPath.test(url.pathname)) return origin + url.pathname;
  const graded =
    /^(.*)\/(?:Graded|Ungraded|AftermarketAuto|AfterAutoGraded)\/[^/]+\/[^/]+$/.exec(
      url.pathname,
    );
  return graded && catalogPath.test(graded[1]) ? origin + url.pathname : null;
}

const comcRecentlyAddedHockey = origin + "/Cards/Hockey,sr";

function marketText(node) {
  return (node?.textContent ?? "").replace(/\s+/g, " ").trim();
}

function isAuction(row, price) {
  return row.matches(".auctionItem, .auction") ||
    Boolean(row.querySelector(".auctionItem, .auctionprice, .currentBid")) ||
    /\b(?:current bid|starting bid|place bid|bid now)\b/i.test(marketText(price));
}

// Inspect only the signed-in card's visible fixed-price rows. The schema
// product price can differ from the discounted price on the listing.
function cardOffers(page, sourceUrl) {
  const root = page.querySelector("#itemDetailsContainer, #ctl00_ContentPlaceHolder1_itemDetailsContainer, .itemDetailsContainer");
  const link = root?.querySelector('[itemprop="offers"] [itemprop="url"]')?.getAttribute("href");
  const unknown = { state: "unverified" };
  if (!link || !root.querySelector('meta[itemprop="priceCurrency"][content="USD"]')) return unknown;
  let canonical;
  try {
    canonical = new URL(link, origin);
  } catch {
    return unknown;
  }
  if (canonical.hostname === "comc.com") canonical.hostname = "www.comc.com";
  const expected = comcSalesUrl(new URL(sourceUrl));
  if (!expected || comcSalesUrl(canonical) !== expected) return unknown;
  const availability = root.querySelector('[itemprop="availability"]')?.getAttribute("content");
  const rows = root.querySelectorAll(".cardinfo.detailsview");
  if (rows.length > 500) return unknown;
  const offers = new Map();
  for (const row of rows) {
    const price = row.querySelector(".cart .carddata .listprice");
    if (isAuction(row, price) || !row.querySelector(".actionarea .buyitnow")) continue;
    const anchor = price?.querySelector('a[title="View Sales Data"]');
    const id = /^hp(\d{1,20})$/.exec(anchor?.id ?? "")?.[1];
    const cents = usdAmount(price);
    if (!id || cents == null || cents <= 0 || cents > 1_000_000_000 ||
        (offers.has(id) && offers.get(id) !== cents)) return unknown;
    offers.set(id, cents);
  }
  if (availability === "https://schema.org/OutOfStock" && !offers.size) return { state: "soldOut" };
  if (!offers.size || availability !== "https://schema.org/InStock") return unknown;
  return { state: "verified", offers: [...offers].map(([id, cents]) => ({ id, cents })) };
}

function detailsMarketRow(row) {
  const link = row.querySelector(".carddata .title a[href]");
  const price = row.querySelector(".carddata .listprice");
  const title = marketText(link);
  const description = marketText(row.querySelector(".carddata .description"));
  const copies = /^(\d{1,3}(?:,\d{3})+|\d+)\s+from\b/i.exec(
    marketText(price?.querySelector(".qty")),
  );
  const auction = isAuction(row, price);
  return {
    link,
    title: title && description ? title + " · " + description : title,
    price,
    copies: copies?.[1],
    format: auction ? "auction" : "fixedPrice",
  };
}

function textMarketRow(row, buyNow) {
  const [set, number, description, , price, , quantity] = row.cells;
  const link = number?.querySelector("a[href]") ??
    row.querySelector('a[href^="/Promotions/eBay_Auction"]');
  const title = marketText(description);
  const cardNumber = marketText(link);
  const copies = /^(\d{1,3}(?:,\d{3})+|\d+)$/.exec(marketText(quantity));
  return {
    link,
    title: title && cardNumber ? title + " · " + marketText(set) + " #" + cardNumber : "",
    price,
    copies: copies?.[1],
    // Buy Now prices and bids have the same markup in the unfiltered Text table.
    format: buyNow ? "fixedPrice" : "unknown",
  };
}

function usdAmount(price) {
  if (/(?:\bCAD\b|\bEUR\b|C\$|€)/.test(marketText(price))) {
    throw new Error("Switch COMC pricing to USD before refreshing.");
  }
  const label = marketText(price?.querySelector('a[title="View Sales Data"]'));
  const amount = /^\$(\d{1,3}(?:,\d{3})+|\d+)\.(\d{2})$/.exec(label);
  return amount
    ? Number(amount[1].replace(/,/g, "")) * 100 + Number(amount[2])
    : null;
}

function readRecentlyAddedMarket(page, allowPromotionOnly = false, textView = false, buyNow = false, auctionListings = null) {
  const sort = page.querySelector("#ctl00_ContentPlaceHolder1_ddSort");
  if (sort?.value !== "r")
    throw new Error("COMC did not show Recently Added hockey cards.");

  const results = textView
    ? [...page.querySelectorAll("#ctl00_ContentPlaceHolder1_gvViewAsText tr")]
        .filter(row => row.cells[0]?.tagName === "TD")
    : page.querySelectorAll(".results .cardinfo.searchresult");
  if (!results.length && auctionListings && /Your search\s+did not return any results/i.test(marketText(page.body))) {
    return null;
  }
  if (!results.length || results.length > 500) {
    throw new Error("COMC did not return a readable hockey result page.");
  }
  const readRow = textView ? textMarketRow : detailsMarketRow;
  const cards = [];
  const seen = new Set();
  const capturedAt = new Date().toISOString();
  for (const result of results) {
    const { link, title, price, copies, format } = readRow(result, buyNow);
    const href = link?.getAttribute("href");
    const url = href ? new URL(href, comcRecentlyAddedHockey) : null;
    // Auction listings use a separate item URL. Preserve the provider's catalogue
    // ID and listing reference so the worker can resolve the exact card if needed.
    if (url?.origin === origin &&
      (url.pathname === "/Promotions/eBay_Auction" ||
        url.pathname.startsWith("/Promotions/eBay_Auction/"))) {
      if (auctionListings && format === "auction" &&
          /^\/Promotions\/eBay_Auction\/[^/]+\/eBay_Auction\/\d+$/.test(url.pathname)) {
        const sales = price?.querySelector('a[title="View Sales Data"]');
        const id = /^hp(\d{1,32})_/.exec(sales?.id ?? "")?.[1];
        if (!id || !title) throw new Error("COMC did not provide an auction catalogue ID.");
        if (!seen.has(url.href)) {
          seen.add(url.href);
          auctionListings.push({
            catalogId: id,
            listingUrl: origin + url.pathname,
            title,
            bidCents: usdAmount(price),
            capturedAt,
          });
        }
      }
      continue;
    }
    const sourceUrl = url ? comcSalesUrl(url) : null;
    if (!sourceUrl || !title)
      throw new Error("COMC changed the market card layout.");
    if (seen.has(sourceUrl)) continue;
    seen.add(sourceUrl);
    const amount = usdAmount(price);
    cards.push({
      title,
      sourceUrl,
      copiesForSale: copies ? Number(copies.replace(/,/g, "")) : null,
      askingCents: format === "unknown" ? null : amount,
      format: format === "fixedPrice" && amount === null ? "unknown" : format,
    });
  }
  if (!cards.length) {
    if (allowPromotionOnly) return null;
    throw new Error("COMC did not return any hockey cards.");
  }
  return { capturedAt, cards };
}

function isComcSignedIn(page, url) {
  return url.origin === origin && /Hello,\s*[^!]+!/i.test(
    page.getElementById("userButton")?.textContent ?? "",
  );
}

function readRecentlyAddedWatch(page, url, pageNumber) {
  const path = "/Cards/Hockey,sr,_RC_SN";
  const expected = path + (pageNumber === 1 ? "" : ",p" + pageNumber);
  if (url.origin !== origin || url.pathname !== expected || url.search) {
    return { error: "COMC did not return the requested watch page." };
  }
  if (!isComcSignedIn(page, url)) {
    const signedOut = [...page.querySelectorAll("a[href]")].some((link) =>
      /^sign in$/i.test(link.textContent?.trim() ?? ""));
    return signedOut
      ? { needsSignIn: true }
      : { error: "COMC sign-in could not be verified." };
  }
  const nextPath = path + ",p" + (pageNumber + 1);
  const next = pageNumber < 10 && [...page.querySelectorAll("a[href]")].some((link) =>
    link.origin === origin && link.pathname === nextPath && !link.search && !link.hash);
  if (pageNumber < 10 && !next) {
    return { error: "COMC did not show a link to the next watch page." };
  }
  try {
    return { capture: readRecentlyAddedMarket(page), next };
  } catch (error) {
    return { error: error.message };
  }
}

function readRecentlyAddedSync(page, url, number, buyNow) {
  const textView = buyNow || number > 1;
  const path = "/Cards/Hockey,sr," + (buyNow ? "vText,fb" : textView ? "vText" : "vDetails");
  const expected = path + (number > 1 ? ",p" + number : "");
  if (url.origin !== origin || url.pathname !== expected || url.search) {
    return { error: "COMC did not return the requested Recently Added page." };
  }
  if (!isComcSignedIn(page, url)) return { needsSignIn: true };
  if (buyNow && !page.querySelector("#ctl00_ContentPlaceHolder1_rbListingFormat_1")?.checked) {
    return { error: "COMC did not show Buy Now listings." };
  }
  try {
    const market = readRecentlyAddedMarket(page, true, textView, buyNow);
    const pages = [...page.querySelectorAll("a[href]")].flatMap(link => {
      if (link.origin !== origin || link.search || link.hash ||
          !link.pathname.startsWith(path + ",p")) return [];
      const value = link.pathname.slice(path.length + 2);
      return /^[1-9]\d*$/.test(value) ? [Number(value)] : [];
    });
    const next = pages.includes(number + 1);
    if (!next && pages.some(value => value > number)) {
      return { error: "COMC did not provide the next consecutive listing page." };
    }
    return { capture: { market, next } };
  } catch (error) {
    return { error: error.message };
  }
}

function searchPageKey(path) {
  const [scope, ...options] = path.split(",");
  let number = 1;
  const filters = options.flatMap(option => {
    if (/^p[1-9]\d*$/.test(option)) {
      number = Number(option.slice(1));
      return [];
    }
    return option.startsWith("_") ? option.slice(1).split("_").map(attr => "_" + attr) : [option];
  }).sort();
  return { scope, filters: filters.join(","), number };
}

function readScopedRecentlyAdded(page, url, requestedPath, number) {
  const requested = searchPageKey(requestedPath);
  const actual = searchPageKey(url.pathname);
  if (url.origin !== origin || url.search || url.hash ||
      actual.scope !== requested.scope || actual.filters !== requested.filters || actual.number !== number) {
    return { error: "COMC did not return the requested filtered search page." };
  }
  if (!isComcSignedIn(page, url)) return { needsSignIn: true };
  const options = requestedPath.split(",");
  const availability = options.includes("os") ? 2 : 1;
  const listing = options.includes("fa") ? 0 : options.includes("fb") ? 1 : 2;
  if (!page.querySelector("#ctl00_ContentPlaceHolder1_rbSearchSoldOut_" + availability)?.checked ||
      !page.querySelector("#ctl00_ContentPlaceHolder1_rbListingFormat_" + listing)?.checked) {
    return { error: "COMC did not apply the requested listing filters." };
  }
  try {
    const auctions = [];
    const market = readRecentlyAddedMarket(page, true, false, false, auctions);
    const pages = [...page.querySelectorAll("a[href]")].flatMap(link => {
      if (link.origin !== origin || link.search || link.hash) return [];
      const key = searchPageKey(link.pathname);
      return key.scope === requested.scope && key.filters === requested.filters ? [key.number] : [];
    });
    const next = pages.includes(number + 1);
    if (!next && pages.some(value => value > number)) {
      return { error: "COMC did not provide the next consecutive search page." };
    }
    return { capture: { market, auctions, next } };
  } catch (error) {
    return { error: error.message };
  }
}

function readAuctionCard(page, url) {
  if (!isComcSignedIn(page, url)) return { needsSignIn: true };
  const link = [...page.querySelectorAll('h3 a[href]')].find(a => comcSalesUrl(new URL(a.href)));
  const source = link && comcSalesUrl(new URL(link.href));
  return source
    ? { capture: { ownedCardUrl: source } }
    : { error: "COMC did not provide a catalogue link for the auction listing." };
}

export { comcRecentlyAddedHockey, comcSalesUrl, readRecentlyAddedMarket, readRecentlyAddedWatch };
