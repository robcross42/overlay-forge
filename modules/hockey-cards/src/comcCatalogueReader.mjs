import { parseComcHtml, visibleText } from "./comcInventoryCapture.mjs";

const origin = "https://www.comc.com";
const allItemsId = "ctl00_ContentPlaceHolder1_rbSearchSoldOut_0";

function searchKey(path) {
  const [route, ...options] = path.replace(/,p\d+$/, "").split(",");
  return route + "\0" + options.sort().join("\0");
}

function catalogCard(link) {
  const url = new URL(link.getAttribute("href"), origin);
  if (url.origin !== origin || url.search || url.hash) return null;
  const parts = url.pathname.split("/").filter(Boolean);
  if (parts[0] !== "Cards" || parts.length < 7 || !/^\d{1,32}$/.test(parts[6]))
    return null;
  // Search-result links describe individual copies, including grades and
  // condition notes. The card subject in the canonical URL has neither.
  let title;
  try { title = decodeURIComponent(parts[5]).replaceAll("_", " ").trim(); }
  catch { return null; }
  return { sourceUrl: origin + "/" + parts.slice(0, 7).join("/"), title };
}

function readCatalogPage(doc, sourceUrl) {
  const url = new URL(sourceUrl);
  if (url.origin !== origin || url.search || url.hash || !url.pathname.startsWith("/Cards/"))
    throw new Error("COMC returned an unexpected catalogue address.");
  const allItems = doc.getElementById(allItemsId);
  if (!(allItems instanceof HTMLInputElement))
    throw new Error("COMC did not show the All Items availability control.");
  const sort = doc.getElementById("ctl00_ContentPlaceHolder1_ddSort")?.value;
  if (!["c", "n", "o"].includes(sort))
    throw new Error("COMC did not show a supported catalogue sort.");
  const pageSize = doc.getElementById("ctl00_ContentPlaceHolder1_ddPageSize")?.value;
  if (!/^\d+$/.test(pageSize ?? ""))
    throw new Error("COMC did not show a readable catalogue page size.");
  const results = [...doc.querySelectorAll(".results .cardinfo.searchresult")];
  if (results.length > 500)
    throw new Error("COMC returned too many cards on one page.");
  const cards = [];
  const seen = new Set();
  for (const result of results) {
    const link = result.querySelector(".carddata .title a[href]");
    const href = link?.getAttribute("href");
    const linkUrl = href ? new URL(href, origin) : null;
    if (linkUrl?.origin === origin &&
        (linkUrl.pathname === "/Promotions/eBay_Auction" ||
         linkUrl.pathname.startsWith("/Promotions/eBay_Auction/"))) continue;
    const card = link && catalogCard(link);
    if (!card || !card.title)
      throw new Error("COMC changed the catalogue card layout.");
    if (seen.has(card.sourceUrl)) continue;
    seen.add(card.sourceUrl);
    const description = visibleText(result.querySelector(".carddata .description"));
    cards.push({ ...card, title: description ? card.title + " · " + description : card.title });
  }
  const pagerNode = doc.querySelector(".currentPage");
  const pageText = pagerNode ? visibleText(pagerNode) : "";
  const match = /^Page\s+(\d{1,5})\s+of\s+([\d,]{1,6})$/i.exec(pageText);
  const query = doc.getElementById("ctl00_txtSearch")?.value?.trim() ?? "";
  const bodyText = visibleText(doc.querySelector("body") ?? doc);
  const emptySearch = !match && results.length === 0 && !doc.querySelector(".results") &&
    !/,p\d+$/.test(url.pathname) && allItems.checked && query &&
    doc.querySelector("title")?.textContent?.includes("matching: " + query) &&
    bodyText.includes("You can also browse items by:");
  if (!match && results.length === 0 &&
      !emptySearch && !/\b(?:no items|no results|no cards)\b/i.test(bodyText))
    throw new Error("COMC did not show a readable catalogue result page.");
  if (!match && results.length > 0 && doc.querySelector(".pagenum,.pgnext"))
    throw new Error("COMC did not show a verifiable catalogue pager.");
  const page = match ? Number(match[1]) : 1;
  const totalPages = match ? Number(match[2].replace(/,/g, "")) : 1;
  if (results.length === 0 && totalPages > 1)
    throw new Error("COMC showed an empty catalogue page despite a multi-page result count.");
  const nextSuffix = ",p" + (page + 1);
  const currentSearch = searchKey(url.pathname);
  const next = [...doc.querySelectorAll("a[href]")]
    .map(link => new URL(link.getAttribute("href"), origin))
    .find(link => link.origin === origin && !link.search && !link.hash &&
      link.pathname.endsWith(nextSuffix) && searchKey(link.pathname) === currentSearch);
  if (page < totalPages && !next)
    throw new Error("COMC did not show the next consecutive catalogue page.");
  if (page > totalPages || totalPages > 20000)
    throw new Error("COMC returned invalid catalogue page numbers.");
  return {
    url: url.href, page, totalPages, cards,
    nextUrl: next ? next.href : null,
    allItems: allItems.checked, pageSize: Number(pageSize), sort,
    filter: /(?:^|,)_RC(?:,|$)/.test(url.pathname) ? "rookie"
      : /(?:^|,)_SN(?:,|$)/.test(url.pathname) ? "numbered" : "all",
    query,
  };
}

function catalogPostback(doc, sourceUrl, target, selections) {
  const form = doc.getElementById("aspnetForm");
  if (!(form instanceof HTMLFormElement) || form.method !== "post")
    throw new Error("COMC did not show a readable catalogue form.");
  const action = new URL(form.getAttribute("action") || sourceUrl, sourceUrl);
  const source = new URL(sourceUrl);
  if (action.origin !== origin || action.pathname !== source.pathname || action.search)
    throw new Error("COMC's catalogue form points outside the card page.");
  const field = name => form.elements.namedItem(name)?.value;
  const count = Number(field("__VIEWSTATEFIELDCOUNT") ?? "1");
  if (!Number.isInteger(count) || count < 1 || count > 20)
    throw new Error("COMC returned unsupported catalogue form state.");
  const body = new URLSearchParams();
  for (const name of ["__VIEWSTATEFIELDCOUNT", "__VIEWSTATEGENERATOR",
    "__VIEWSTATEENCRYPTED", "__EVENTVALIDATION", "__LASTFOCUS"]) {
    const value = field(name);
    if (typeof value === "string") body.set(name, value);
  }
  for (let i = 0; i < count; i += 1) {
    const name = "__VIEWSTATE" + (i || "");
    const value = field(name);
    if (!value) throw new Error("COMC did not return the catalogue form state.");
    body.set(name, value);
  }
  const search = field("ctl00$txtSearch");
  if (typeof search === "string") body.set("ctl00$txtSearch", search);
  for (const [name, value] of Object.entries(selections)) body.set(name, value);
  body.set("__EVENTTARGET", target);
  body.set("__EVENTARGUMENT", "");
  return { url: action.href, body };
}

async function postbackCatalog(doc, sourceUrl, target, selections) {
  const { url, body } = catalogPostback(doc, sourceUrl, target, selections);
  const response = await fetch(url, {
    method: "POST", body, credentials: "same-origin", cache: "no-store",
    redirect: "follow", signal: AbortSignal.timeout(25000),
  });
  if (!response.ok)
    throw new Error("COMC returned HTTP " + response.status + " while setting catalogue filters.");
  const finalUrl = new URL(response.url);
  if (finalUrl.origin !== origin || !finalUrl.pathname.startsWith("/Cards/"))
    throw new Error("COMC redirected the catalogue outside its card pages.");
  return { doc: parseComcHtml(await response.text()), url: finalUrl.href };
}

async function readAllItemsCatalog(doc, sourceUrl) {
  const allItems = doc.getElementById(allItemsId);
  if (!(allItems instanceof HTMLInputElement))
    throw new Error("COMC did not show the All Items availability control.");
  if (!allItems.checked) {
    ({ doc, url: sourceUrl } = await postbackCatalog(doc, sourceUrl,
      "ctl00$ContentPlaceHolder1$rbSearchSoldOut$0",
      { "ctl00$ContentPlaceHolder1$rbSearchSoldOut": "t" }));
  }
  let page = readCatalogPage(doc, sourceUrl);
  if (!page.allItems || (!allItems.checked && page.page !== 1))
    throw new Error("COMC did not activate All Items.");
  if (page.pageSize !== 100) {
    if (page.page !== 1)
      throw new Error("COMC changed the catalogue page size during pagination.");
    ({ doc, url: sourceUrl } = await postbackCatalog(doc, sourceUrl,
      "ctl00$ContentPlaceHolder1$ddPageSize",
      { "ctl00$ContentPlaceHolder1$rbSearchSoldOut": "t",
        "ctl00$ContentPlaceHolder1$ddSort": page.sort,
        "ctl00$ContentPlaceHolder1$ddPageSize": "100" }));
    page = readCatalogPage(doc, sourceUrl);
    if (!page.allItems || page.page !== 1 || page.pageSize !== 100)
      throw new Error("COMC did not activate 100 cards per page.");
  }
  if (page.totalPages > 100 && page.sort === "c") {
    if (page.page !== 1 || page.totalPages > 200)
      throw new Error("COMC catalogue needs a narrower search to cover all pages.");
    ({ doc, url: sourceUrl } = await postbackCatalog(doc, sourceUrl,
      "ctl00$ContentPlaceHolder1$ddSort",
      { "ctl00$ContentPlaceHolder1$rbSearchSoldOut": "t",
        "ctl00$ContentPlaceHolder1$ddSort": "n",
        "ctl00$ContentPlaceHolder1$ddPageSize": "100" }));
    const newest = readCatalogPage(doc, sourceUrl);
    if (!newest.allItems || newest.page !== 1 || newest.pageSize !== 100 ||
        newest.sort !== "n" || newest.totalPages !== page.totalPages)
      throw new Error("COMC did not activate Newest sort for the catalogue.");
    page = newest;
  }
  return page;
}

export { readAllItemsCatalog, readCatalogPage };
