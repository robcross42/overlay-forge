import { ComcHttpError, defaultComcPagePaceMs, parseComcHtml, visibleText } from "./comcInventoryCapture.mjs";

const formPrefix = "ctl00_ContentPlaceHolder1_";
const salesTableId = formPrefix + "gvItemsSold";
const salesPagerControl = "ctl00$ContentPlaceHolder1$gvItemsSold";
const salesPageLimit = 999;
const salesRowLimit = 20_000;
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

function parseRecentSalesPage(html) {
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
    visibleText(header?.cells[2] ?? table) !== "Grade & Notes" ||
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
    const money = /^\$(\d{1,3}(?:,\d{3})+|\d+)\.(\d{2})$/.exec(
      visibleText(row.cells[3] ?? row),
    );
    const month = date ? months.indexOf(date[1]) + 1 : 0;
    if (!date || !money || !month || !row.cells[2])
      throw new Error("A Recent Sales row has an unsupported date or price.");
    return {
      soldOn: [
        date[3],
        String(month).padStart(2, "0"),
        date[2].padStart(2, "0"),
      ].join("-"),
      priceCents: Number(money[1].replace(/,/g, "")) * 100 + Number(money[2]),
      currency: "USD",
      itemUid: null,
      gradeNotes: visibleText(row.cells[2]),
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

function saleCounts(sales) {
  const counts = new Map();
  for (const { priceCents, currency, itemUid, gradeNotes } of sales) {
    const key = JSON.stringify([priceCents, currency, itemUid, gradeNotes]);
    counts.set(key, (counts.get(key) ?? 0) + 1);
  }
  return counts;
}

function trackVerifiedOverlap(savedRows) {
  const savedDays = new Map();
  for (const sale of savedRows) {
    if (!savedDays.has(sale.soldOn)) savedDays.set(sale.soldOn, []);
    savedDays.get(sale.soldOn).push(sale);
  }
  if (savedDays.size < 2) return null;
  const days = new Map();
  for (const [date, rows] of savedDays) {
    days.set(date, { index: days.size, counts: saleCounts(rows) });
  }
  let start = 0;
  let next = 1;
  let previousMatch = -2;

  return (sales) => {
    for (; next < sales.length; next += 1) {
      const date = sales[start].soldOn;
      if (sales[next].soldOn === date) continue;
      const known = days.get(date);
      const observed = saleCounts(sales.slice(start, next));
      const matches = known && observed.size === known.counts.size &&
        [...observed].every(([key, count]) => known.counts.get(key) === count);
      // Seeing an older date closes this entire day's group, even if it
      // crossed a page boundary. Require two consecutive matching days.
      if (matches && known.index === previousMatch + 1) return next;
      previousMatch = matches ? known.index : -2;
      start = next;
    }
    return 0;
  };
}

function latestCompleteSale(sales, hasMore, oldestObservedDate) {
  if (!sales.length || (hasMore && sales[0].soldOn === oldestObservedDate)) return undefined;
  const soldOn = sales[0].soldOn;
  let minPriceCents = sales[0].priceCents;
  let maxPriceCents = minPriceCents;
  for (const sale of sales) {
    if (sale.soldOn !== soldOn) break;
    minPriceCents = Math.min(minPriceCents, sale.priceCents);
    maxPriceCents = Math.max(maxPriceCents, sale.priceCents);
  }
  return { soldOn, minPriceCents, maxPriceCents };
}

function marketPriceDeferral(latestSale, checkpoint) {
  if (!latestSale) return undefined;
  if (Number.isInteger(checkpoint?.stopBelowCents) && latestSale.maxPriceCents < checkpoint.stopBelowCents) {
    return "belowMinimum";
  }
  if (Number.isInteger(checkpoint?.stopAboveCents) && latestSale.minPriceCents > checkpoint.stopAboveCents) {
    return "aboveMaximum";
  }
  return undefined;
}

function calendarDay(value) {
  const parts = /^(\d{4})-(\d{2})-(\d{2})$/.exec(value ?? "");
  if (!parts) return undefined;
  const [year, month, day] = parts.slice(1).map(Number);
  const date = new Date(Date.UTC(year, month - 1, day));
  if (year < 2000 || year > 2100 || date.getUTCFullYear() !== year ||
      date.getUTCMonth() !== month - 1 || date.getUTCDate() !== day) return undefined;
  return date.getTime() / 86_400_000;
}

function activityDate() {
  const now = new Date();
  return [now.getFullYear(), String(now.getMonth() + 1).padStart(2, "0"),
    String(now.getDate()).padStart(2, "0")].join("-");
}

function verifiedNoSalesLayout(html) {
  // The native window has already verified the exact signed-in card URL. A
  // missing grid alone may be an incomplete/malformed card page, not zero sales.
  return html.querySelector('meta[itemprop="priceCurrency"][content="USD"]') !== null &&
    html.getElementById(formPrefix + "sportLink") !== null &&
    Boolean(html.querySelector("h1")?.textContent?.trim()) &&
    html.querySelector("#itemDetailsContainer, #ctl00_ContentPlaceHolder1_itemDetailsContainer, .itemDetailsContainer") !== null &&
    /Hello,\s*[^!]+!/i.test(html.getElementById("userButton")?.textContent ?? "") &&
    !html.querySelector('[id*="gvItemsSold" i], [id*="RecentSales" i]');
}

function salesActivity(sales, hasMore, ordered, asOf, settings, noRecordedSales = false, oldestObservedDate = sales.at(-1)?.soldOn) {
  const windows = [...new Set([7, 30, ...(settings?.minimumSales > 0 ? [settings.minimumLookbackDays] : [])])]
    .sort((a, b) => a - b);
  const today = calendarDay(asOf);
  const ages = sales.map(sale => {
    const day = calendarDay(sale.soldOn);
    return day === undefined ? undefined : today - day;
  }).filter(age => Number.isFinite(age) && age >= 0);
  const verified = ordered && ages.length === sales.length;
  const oldestAge = today - calendarDay(oldestObservedDate);
  return {
    asOf,
    latestSaleOn: verified && sales.length ? sales[0].soldOn : null,
    noRecordedSales,
    counts: windows.map(days => ({
      days,
      count: ages.filter(age => age <= days).length,
      complete: noRecordedSales || (verified && sales.length > 0 &&
        (!hasMore || oldestAge > days)),
    })),
  };
}

function activityDeferral(activity, settings) {
  if (!settings) return undefined;
  if (activity.noRecordedSales) {
    return settings.noSalesCooldownDays > 0 ? "noRecordedSales" : undefined;
  }
  if (!activity.latestSaleOn) return undefined;
  const age = calendarDay(activity.asOf) - calendarDay(activity.latestSaleOn);
  if (settings.inactivityDays > 0 && age > settings.inactivityDays) return "inactive";
  const window = activity.counts.find(value => value.days === settings.minimumLookbackDays);
  if (settings.minimumSales > 0 && window?.complete && window.count < settings.minimumSales) {
    return "lowVolume";
  }
  return undefined;
}

function minimumVolumeResolved(activity, settings) {
  if (!settings?.minimumSales || activity.noRecordedSales) return true;
  const window = activity.counts.find(value => value.days === settings.minimumLookbackDays);
  return Boolean(window && (window.complete || window.count >= settings.minimumSales));
}

async function readAllRecentSales(initial, sourceUrl, checkpoint = null, maxPages = salesPageLimit, paceMs = defaultComcPagePaceMs) {
  const lastPage = Math.min(maxPages, salesPageLimit);
  const signal = AbortSignal.timeout(1_200_000);
  const options = { credentials: "same-origin", redirect: "error", cache: "no-store", signal };
  async function load(url, step, request = {}) {
    const response = await fetch(url, { ...options, ...request });
    if (!response.ok) throw new ComcHttpError(response, step);
    const html = parseComcHtml(await response.text());
    if (!html.querySelector('meta[itemprop="priceCurrency"]')) {
      throw new Error("COMC did not return a readable hockey card page.");
    }
    return parseRecentSalesPage(html);
  }

  const asOf = activityDate();
  // A standard catalogue URL and an empty transaction Grade & Notes cell are
  // both required for raw-card comparisons. Retain every observed sale row.
  const rawScope = new URL(sourceUrl).pathname.split("/").filter(Boolean).length === 7;
  const settings = rawScope ? checkpoint?.marketActivity : undefined;
  let currentPage = parseRecentSalesPage(initial);
  if (!currentPage) {
    const noRecordedSales = verifiedNoSalesLayout(initial);
    const activity = salesActivity([], !noRecordedSales, true, asOf, settings, noRecordedSales);
    return { sales: [], pages: 0, limited: !noRecordedSales, salesActivity: rawScope ? activity : undefined,
      activityDeferralReason: activityDeferral(activity, settings) };
  }
  if (currentPage.pager && selectedSalesPage(currentPage.pager) !== 1) {
    // The toolbar action can start on a page the user previously paged to.
    currentPage = await load(sourceUrl, "COMC card page (GET)");
  }

  const sales = [];
  let overlap = trackVerifiedOverlap(checkpoint?.savedRows ?? []);
  let head;
  let unchangedHead = false;
  let ordered = true;
  let latestSale;
  for (let page = 1; page <= lastPage; page += 1) {
    if (!currentPage || (currentPage.pager ? selectedSalesPage(currentPage.pager) !== page : page !== 1)) {
      throw new Error("COMC did not return the expected Recent Sales page " + page + ".");
    }
    const newestFirst = currentPage.sales.every((sale, i, rows) => {
      const preceding = i ? rows[i - 1] : sales.at(-1);
      return !preceding || preceding.soldOn >= sale.soldOn;
    });
    ordered = ordered && newestFirst;
    if (!ordered) {
      overlap = null;
      latestSale = undefined;
    }
    sales.push(...currentPage.sales);
    if (sales.length > salesRowLimit) throw new Error("The Recent Sales table exceeds the 20,000-sale scan limit.");
    const argument = currentPage.pager && nextSalesPageArgument(currentPage.pager, page);
    // An older row (or the end of the table) closes the newest full sale day.
    // If the first page is all one date, read further before applying price triage.
    const rawSales = rawScope ? sales.filter(sale => sale.gradeNotes === "") : [];
    const oldestObservedDate = sales.at(-1)?.soldOn;
    if (rawScope && ordered && !latestSale) latestSale = latestCompleteSale(rawSales, Boolean(argument), oldestObservedDate);
    const priceDeferralReason = marketPriceDeferral(latestSale, checkpoint);
    const activity = salesActivity(rawSales, Boolean(argument), ordered, asOf, settings,
      rawScope && rawSales.length === 0 && !argument, oldestObservedDate);
    const activityDeferralReason = activityDeferral(activity, settings);
    const defer = priceDeferralReason || activityDeferralReason;
    const volumeResolved = minimumVolumeResolved(activity, settings);
    const evidence = { latestSale, priceDeferralReason, salesActivity: rawScope ? activity : undefined, activityDeferralReason };
    if (page === 1 && currentPage.sales.length > 0) {
      if (newestFirst && (!argument || currentPage.sales[0].soldOn > currentPage.sales.at(-1).soldOn)) {
        head = JSON.stringify([Boolean(argument), currentPage.sales]);
        unchangedHead = head === checkpoint?.previousHead;
        if (unchangedHead && (defer || volumeResolved)) {
          return { sales: [], pages: page, head, unchanged: true, ...evidence,
            limited: Boolean(defer && argument) };
        }
      }
    }
    if (defer) {
      return { sales, pages: page, head, ...evidence, limited: Boolean(argument) };
    }
    if (!argument) return { sales, pages: page, head, ...evidence };
    // An unchanged head or overlap can establish import idempotency without
    // establishing the selected turnover window. Continue until the rule is
    // resolved, but keep any pages read while gathering the extra evidence.
    if (unchangedHead && ordered && volumeResolved) {
      return { sales, pages: page, head, ...evidence, limited: true };
    }
    const verifiedThrough = volumeResolved ? overlap?.(sales) : undefined;
    if (verifiedThrough) {
      return { sales: sales.slice(0, verifiedThrough), pages: page, head, incremental: true, ...evidence };
    }
    if (page === lastPage) {
      if (lastPage < salesPageLimit) return { sales, pages: page, limited: true, ...evidence };
      break;
    }
    const { url, body } = pageTurn(currentPage.pager, sourceUrl, argument);
    await new Promise((resolve) => setTimeout(resolve, paceMs));
    currentPage = await load(url, "Recent Sales page " + (page + 1) + " (POST)", { method: "POST", body });
  }
  throw new Error("COMC Recent Sales exceeds the 999-page scan limit.");
}

export { nextSalesPageArgument, parseRecentSalesPage, salesPageArgument, salesPageLimit, salesPagerControl, salesRowLimit, selectedSalesPage, readAllRecentSales };
