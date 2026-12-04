import {
  parseComcHtml,
  parseRecentSalesPage,
  nextSalesPageArgument,
  salesPageLimit,
  salesPagerControl,
  salesRowLimit,
  selectedSalesPage,
} from "../../modules/hockey-cards/src/comcCapture";

function pageTurn(pager, sourceUrl, argument) {
  const form = pager.closest("form");
  if (!form || form.method !== "post") throw new Error("The Recent Sales pager has no POST form.");
  const action = new URL(form.getAttribute("action") || sourceUrl, sourceUrl);
  const source = new URL(sourceUrl);
  if (action.origin !== source.origin || action.pathname !== source.pathname ||
      action.username || action.password) {
    throw new Error("The Recent Sales pager points outside this COMC card.");
  }

  // Send only ASP.NET page state and the verified sales pagination command.
  // Never include any listing, purchase, or offer controls from the card form.
  const fields = new URLSearchParams();
  const field = (name) => form.elements.namedItem(name)?.value;
  const stateCount = Number(field("__VIEWSTATEFIELDCOUNT") ?? "1");
  if (!Number.isInteger(stateCount) || stateCount < 1 || stateCount > 20) {
    throw new Error("COMC returned unsupported Recent Sales page state.");
  }
  for (const name of ["__VIEWSTATEFIELDCOUNT", "__VIEWSTATEGENERATOR",
    "__VIEWSTATEENCRYPTED", "__EVENTVALIDATION", "__LASTFOCUS"]) {
    const value = field(name);
    if (typeof value === "string") fields.set(name, value);
  }
  for (let index = 0; index < stateCount; index += 1) {
    const name = "__VIEWSTATE" + (index || "");
    const value = field(name);
    if (!value) throw new Error("COMC did not return the state needed for the next sales page.");
    fields.set(name, value);
  }
  fields.set("__EVENTTARGET", salesPagerControl);
  fields.set("__EVENTARGUMENT", argument);
  return { url: action.origin + action.pathname + action.search, body: fields };
}

export async function readAllRecentSales(initial, sourceUrl) {
  const signal = AbortSignal.timeout(150_000);
  const options = { credentials: "same-origin", redirect: "error", cache: "no-store", signal };
  async function load(url, request = {}) {
    const response = await fetch(url, { ...options, ...request });
    if (!response.ok) throw new Error("COMC returned HTTP " + response.status + " while reading Recent Sales.");
    return parseRecentSalesPage(parseComcHtml(await response.text()));
  }

  let currentPage = parseRecentSalesPage(initial);
  if (!currentPage) return { sales: [], pages: 0 };
  if (currentPage.pager && selectedSalesPage(currentPage.pager) !== 1) {
    // The toolbar action can start on a page the user previously paged to.
    currentPage = await load(sourceUrl);
  }

  const sales = [];
  for (let page = 1; page <= salesPageLimit; page += 1) {
    if (!currentPage || (currentPage.pager ? selectedSalesPage(currentPage.pager) !== page : page !== 1)) {
      throw new Error("COMC did not return the expected Recent Sales page " + page + ".");
    }
    sales.push(...currentPage.sales);
    if (sales.length > salesRowLimit) throw new Error("The Recent Sales table exceeds the 2,000-sale scan limit.");
    const argument = currentPage.pager && nextSalesPageArgument(currentPage.pager, page);
    if (!argument) return { sales, pages: page };
    if (page === salesPageLimit) break;
    const { url, body } = pageTurn(currentPage.pager, sourceUrl, argument);
    await new Promise((resolve) => setTimeout(resolve, 500));
    currentPage = await load(url, { method: "POST", body });
  }
  throw new Error("COMC Recent Sales exceeds the 100-page scan limit.");
}
