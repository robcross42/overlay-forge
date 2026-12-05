import { parseComcHtml, visibleText } from "./comcInventoryCapture.mjs";

const formPrefix = "ctl00_ContentPlaceHolder1_";
const salesTableId = formPrefix + "gvItemsSold";
const salesPagerControl = "ctl00$ContentPlaceHolder1$gvItemsSold";
const salesPageLimit = 100;
const salesRowLimit = 2_000;
const salesPageArgument = /^Page\$(?:[1-9]\d{0,2}|Next|Prev|First|Last)$/;
const salesPostback = /^javascript:__doPostBack\('ctl00\$ContentPlaceHolder1\$gvItemsSold','([^']+)'\);?$/;

const months = [
  "Jan",
  "Feb",
  "Mar",
  "Apr",
  "May",
  "Jun",
  "Jul",
  "Aug",
  "Sep",
  "Oct",
  "Nov",
  "Dec",
];

function usdCents(text) {
  const match = /^\$(\d{1,3}(?:,\d{3})+|\d+)\.(\d{2})$/.exec(text.trim());
  return match ? Number(match[1].replace(/,/g, "")) * 100 + Number(match[2]) : null;
}

// Generic "Sale Price" and "View Sales Data" labels do not identify a price basis.
function explicitPriceBasis(label) {
  if (/^(?:seller ask|seller price|sale price excluding shipping and handling)$/i.test(label))
    return { kind: "sellerAsk" };
  const bundled = /^(?:buy price|sale price) including (\$[\d.,]+) shipping and handling$/i.exec(label);
  const handlingCents = bundled ? usdCents(bundled[1]) : null;
  return handlingCents > 0 ? { kind: "buyerFacing", handlingCents } : null;
}

function parseRecentSalesPage(html, trial = false) {
  const table = html.getElementById(salesTableId);
  if (!(table instanceof HTMLTableElement)) return null;
  const currency = html
    .querySelector('meta[itemprop="priceCurrency"]')
    ?.getAttribute("content");
  if (currency !== "USD")
    throw new Error("The COMC card page does not confirm USD pricing.");
  const [header, ...rows] = [...table.rows];
  if (
    visibleText(header?.cells[0] ?? table) !== "Date" ||
    visibleText(header?.cells[3] ?? table) !== "Sale Price"
  ) {
    throw new Error("COMC changed the Recent Sales table layout.");
  }
  // The GridView can render a pager in a full-width table row.
  const pager = rows.find(
    (row) =>
      row.cells.length === 1 &&
      row.cells[0].colSpan >= header.cells.length &&
      row.cells[0].querySelector("table, a[href]"),
  );
  const saleRows = rows.filter((row) => row !== pager);
  const sales = saleRows.map((row) => {
    const date = /^(\w{3}) (\d{1,2}), (\d{4})$/.exec(
      visibleText(row.cells[0] ?? row),
    );
    const priceCents = usdCents(visibleText(row.cells[3] ?? row));
    const month = date ? months.indexOf(date[1]) + 1 : 0;
    if (!date || priceCents === null || !month)
      throw new Error("A Recent Sales row has an unsupported date or price.");
    return {
      soldOn: [
        date[3],
        String(month).padStart(2, "0"),
        date[2].padStart(2, "0"),
      ].join("-"),
      priceCents,
      currency: "USD",
      itemUid: null,
      ...(trial ? {
        gradeNotes: visibleText(row.cells[2] ?? row),
        transaction: visibleText(row.cells[4] ?? row),
        basis: explicitPriceBasis((row.cells[3]?.title || header.cells[3]?.title || "").trim()),
      } : {}),
    };
  });
  return { sales, pager };
}

function selectedSalesPage(pager) {
  const numbers = [...pager.querySelectorAll("[aria-current='page'], span, b, strong")]
    .filter((node) => !node.closest("a"))
    .map(visibleText)
    .filter((text) => /^[1-9]\d{0,2}$/.test(text));
  const pages = [...new Set(numbers)];
  if (pages.length !== 1)
    throw new Error("Could not verify the current COMC Recent Sales page.");
  return Number(pages[0]);
}

function nextSalesPageArgument(pager, page) {
  const argumentsByLink = [...pager.querySelectorAll("a[href]")].map((link) => {
    const argument = salesPostback.exec(link.getAttribute("href")?.trim() ?? "")?.[1];
    return argument && salesPageArgument.test(argument) ? argument : undefined;
  });
  if (argumentsByLink.some((argument) => argument === undefined))
    throw new Error("COMC returned an unfamiliar Recent Sales pager.");
  const next = "Page$" + (page + 1);
  if (argumentsByLink.includes(next)) return next;
  if (argumentsByLink.includes("Page$Next")) return "Page$Next";
  if (argumentsByLink.some((argument) =>
    argument === "Page$Last" || Number(argument?.slice(5)) > page))
    throw new Error("COMC did not provide the next consecutive Recent Sales page.");
  return null;
}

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

async function readAllRecentSales(initial, sourceUrl, trialSince) {
  const signal = AbortSignal.timeout(trialSince ? 35_000 : 150_000);
  const options = { credentials: "same-origin", redirect: "error", cache: "no-store", signal };
  async function load(url, step, request = {}) {
    const response = await fetch(url, { ...options, ...request });
    if (!response.ok) throw new Error("COMC returned HTTP " + response.status + " for " + step + ".");
    const html = parseComcHtml(await response.text());
    if (!html.querySelector('meta[itemprop="priceCurrency"]')) {
      throw new Error("COMC did not return a readable hockey card page.");
    }
    return parseRecentSalesPage(html, Boolean(trialSince));
  }

  let currentPage = parseRecentSalesPage(initial, Boolean(trialSince));
  if (!currentPage) return { sales: [], pages: 0, ...(trialSince ? { salesComplete: false } : {}) };
  if (currentPage.pager && selectedSalesPage(currentPage.pager) !== 1) {
    // The toolbar action can start on a page the user previously paged to.
    currentPage = await load(sourceUrl, "the COMC card page (GET)");
  }

  const sales = [];
  const limit = trialSince ? 4 : salesPageLimit;
  for (let page = 1; page <= limit; page += 1) {
    if (!currentPage || (currentPage.pager ? selectedSalesPage(currentPage.pager) !== page : page !== 1)) {
      throw new Error("COMC did not return the expected Recent Sales page " + page + ".");
    }
    sales.push(...currentPage.sales);
    if (sales.length > salesRowLimit) throw new Error("The Recent Sales table exceeds the 2,000-sale scan limit.");
    const argument = currentPage.pager && nextSalesPageArgument(currentPage.pager, page);
    if (trialSince) {
      const descending = sales.every(({ soldOn }, index) => !index || soldOn <= sales[index - 1].soldOn);
      const covered = descending && (!argument || sales.at(-1)?.soldOn < trialSince);
      if (covered || !argument || page === limit) {
        return { sales, pages: page, salesComplete: covered };
      }
    }
    if (!argument) return { sales, pages: page };
    if (page === salesPageLimit) break;
    const { url, body } = pageTurn(currentPage.pager, sourceUrl, argument);
    await new Promise((resolve) => setTimeout(resolve, 500));
    currentPage = await load(url, "Recent Sales page " + (page + 1) + " (POST)", { method: "POST", body });
  }
  throw new Error("COMC Recent Sales exceeds the 100-page scan limit.");
}

function readTrialCopies(page) {
  const usd = page.querySelector('meta[itemprop="priceCurrency"]')?.content === "USD";
  const panels = [...page.querySelectorAll(".cardinfo.detailsview")];
  const copies = [];
  if (!usd || panels.length > 100) return { copies, copiesComplete: false };

  for (const panel of panels) {
    const notes = [...panel.querySelectorAll(".carddetails")].map(visibleText).filter(Boolean);
    if (notes.some((note) => !/^Uncirculated(?: - Stock Image)?$/i.test(note))) continue;
    const buy = panel.querySelector(".buyitnow");
    const own = Boolean(panel.querySelector("a[title='Edit Price'], a[title='Edit Asking Price']"));
    if (!buy && !own) continue;
    const owner = panel.querySelector(".ownerdetails");
    const itemId = /\bItem:\s*(\d+)\b/.exec(visibleText(owner ?? panel))?.[1];
    const price = panel.querySelector(".listprice a");
    const amount = price ? usdCents(visibleText(price)) : null;
    if (!itemId || amount === null) continue;
    const group = price.closest(".listprice");
    const basis = explicitPriceBasis((group?.title || price.title || "").trim());
    const quote = buy?.title ? usdCents(buy.title.replace(/^Buy Now (?:for )?/i, "")) : null;
    const time = panel.querySelector("time[datetime][title='Listed']");
    const datetime = time?.getAttribute("datetime");
    copies.push({
      itemId,
      displayedCents: amount,
      acquisitionCents: quote === amount ? quote : null,
      basis,
      own,
      listedAt: datetime && Number.isFinite(Date.parse(datetime)) ? datetime : null,
    });
  }
  const pager = page.getElementById(formPrefix + "pnlDetails")?.nextElementSibling;
  const singlePage = /\bPage 1 of 1\b/i.test(visibleText(pager ?? page.body));
  return { copies, copiesComplete: singlePage && copies.length === panels.length };
}

async function readTrialCard(initial, sourceUrl, since) {
  const result = await readAllRecentSales(initial, sourceUrl, since);
  const sales = result.sales.map(({ currency, itemUid, ...row }) => row);
  return { trialCard: { sales, salesComplete: result.salesComplete, ...readTrialCopies(initial) } };
}

export { nextSalesPageArgument, parseRecentSalesPage, salesPageArgument, salesPageLimit, salesPagerControl, salesRowLimit, selectedSalesPage, readAllRecentSales, readTrialCard };
