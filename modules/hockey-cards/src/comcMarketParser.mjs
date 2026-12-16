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

function readRecentlyAddedMarket(page, allowPromotionOnly = false) {
  const sort = page.querySelector(
    "#ctl00_ContentPlaceHolder1_ddSort",
  );
  if (sort?.value !== "r")
    throw new Error("COMC did not show Recently Added hockey cards.");

  const results = page.querySelectorAll(
    ".results .cardinfo.searchresult",
  );
  if (!results.length || results.length > 500) {
    throw new Error("COMC did not return a readable hockey result page.");
  }
  const text = (node) =>
    (node?.textContent ?? "").replace(/\s+/g, " ").trim();
  const cards = [];
  const seen = new Set();
  for (const result of results) {
    const link = result.querySelector(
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
  if (!cards.length) {
    if (allowPromotionOnly) return null;
    throw new Error("COMC did not return any hockey cards.");
  }
  return { capturedAt: new Date().toISOString(), cards };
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

function readRecentlyAddedSync(page, url, number) {
  const path = "/Cards/Hockey,sr";
  const expected = path + (number === 1 ? "" : ",p" + number);
  if (url.origin !== origin || url.pathname !== expected || url.search) {
    return { error: "COMC did not return the requested Recently Added page." };
  }
  if (!isComcSignedIn(page, url)) return { needsSignIn: true };
  try {
    const market = readRecentlyAddedMarket(page, true);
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

export { comcRecentlyAddedHockey, comcSalesUrl, readRecentlyAddedMarket, readRecentlyAddedWatch };
