import { comcSalesUrl } from "./comcMarketParser.mjs";
export { comcSalesUrl };
import type { SaleRow } from "./ComcSalesHistory";

const origin = "https://www.comc.com";
export const inventoryManagerUrl = origin + "/Manage/Inventory";
const formPrefix = "ctl00_ContentPlaceHolder1_";
const salesTableId = formPrefix + "gvItemsSold";
export const salesPagerControl = "ctl00$ContentPlaceHolder1$gvItemsSold";
export const salesPageLimit = 100;
export const salesRowLimit = 2_000;
const salesPageArgument = /^Page\$(?:[1-9]\d{0,2}|Next|Prev|First|Last)$/;
const salesPostback = /^javascript:__doPostBack\('ctl00\$ContentPlaceHolder1\$gvItemsSold','([^']+)'\);?$/;
const pageLink =
  /^javascript:__doPostBack\('ctl00\$ContentPlaceHolder1\$gvInventory','Page\$(\d+)'\);?$/;
const statuses = {
  "For Sale": "forSale",
  "Not For Sale": "notForSale",
  "Ready to Ship": "readyToShip",
  "Asking Price Not Set": "unpriced",
} as const;
type Status = (typeof statuses)[keyof typeof statuses];

type CapturedItem = {
  itemId: string;
  title: string;
  status: Status;
  asking: string;
  list: string;
};
type CapturedPage = { page: number; hasMore: boolean; rows: CapturedItem[] };
export type InventoryCapture = { pages: CapturedPage[] };
export type InventoryCaptureResult = {
  pages: number;
  items: number;
  partial: boolean;
};
export type SalesObservation = { sourceUrl: string; sales: SaleRow[] };

type HarEntry = {
  request?: HarRequest;
  response?: {
    status?: number;
    content?: { text?: string; encoding?: string };
  };
};

type HarRequest = {
  url?: string;
  method?: string;
  postData?: { text?: string; params?: { name?: string; value?: string }[] };
};

async function* comcPages(
  file: File,
  matches: (url: URL, request: HarRequest) => boolean,
) {
  if (file.size > 512 * 1024 * 1024) {
    throw new Error(
      "This capture is too large. Export only the COMC visits you need.",
    );
  }
  let entries: HarEntry[];
  try {
    entries = JSON.parse(await file.text()).log.entries;
    if (!Array.isArray(entries)) throw new Error();
  } catch {
    throw new Error("Select a valid HAR file exported from Brave.");
  }
  for (const entry of entries) {
    const request = entry?.request;
    const address = request?.url;
    const content = entry?.response?.content;
    if (
      !address ||
      entry.response?.status !== 200 ||
      typeof content?.text !== "string"
    )
      continue;
    let url: URL;
    try {
      url = new URL(address);
    } catch {
      continue;
    }
    if (
      url.origin !== origin ||
      url.username ||
      url.password ||
      !matches(url, request)
    )
      continue;
    const markup =
      content.encoding === "base64"
        ? new TextDecoder().decode(
            Uint8Array.from(atob(content.text), (c) => c.charCodeAt(0)),
          )
        : content.text;
    yield { url, request, html: parseComcHtml(markup) };
  }
}

export function parseComcHtml(markup: string): DocumentFragment {
  // A template keeps captured scripts, forms, and remote assets inert.
  const template = document.createElement("template");
  template.innerHTML = markup;
  return template.content;
}

function visibleText(element: Element): string {
  const copy = element.cloneNode(true) as Element;
  copy.querySelectorAll("br").forEach((br) => br.replaceWith(" "));
  copy.querySelectorAll("script, style").forEach((node) => node.remove());
  return (copy.textContent ?? "").replace(/\s+/g, " ").trim();
}

export function parseInventoryPage(html: DocumentFragment) {
  const grid = html.getElementById(formPrefix + "gvInventory");
  if (!(grid instanceof HTMLTableElement)) return null;
  const account = html
    .getElementById("userButton")
    ?.textContent?.match(/Hello,\s*([^!]+)!/)?.[1]
    ?.trim();
  const filter = html.querySelector<HTMLSelectElement>(
    "#" + formPrefix + "ddlPriceSettings",
  );
  const search = html.querySelector<HTMLInputElement>(
    "#" + formPrefix + "txtFilterResults",
  );
  const order = html.querySelector<HTMLSelectElement>(
    "#" + formPrefix + "ddlOrderBy",
  );
  const pageSize = html.querySelector<HTMLSelectElement>(
    "#" + formPrefix + "ddItems",
  );
  const pageNumber = html.querySelector<HTMLInputElement>(
    "#" + formPrefix + "txtGoTo",
  );
  if (
    !account ||
    !order?.value ||
    !pageSize?.value ||
    filter?.value !== "all" ||
    search?.value !== "" ||
    !grid.textContent?.includes("Asking Price") ||
    !/^\d{1,5}$/.test(pageNumber?.value ?? "")
  ) {
    throw new Error(
      "Capture signed-in Inventory Manager with All selected and the search box empty.",
    );
  }
  if (/\b(?:CAD|EUR)\b|C\$|€/.test(visibleText(grid))) {
    throw new Error("Capture inventory with US dollar pricing.");
  }
  const context = JSON.stringify([account, order.value, pageSize.value]);

  const page = Number(pageNumber?.value);
  const links = [...grid.querySelectorAll("a[href]")].map(
    (a) => a.getAttribute("href")?.trim() ?? "",
  );
  const pager = links.filter((link) => link.includes("__doPostBack"));
  const targets = pager.map((link) => pageLink.exec(link)?.[1]);
  const hasMore = targets.some((target) => Number(target) > page);
  if (targets.some((target) => target === undefined)) {
    throw new Error(
      "COMC pagination changed. This capture could not be verified.",
    );
  }
  const rows = [
    ...grid.querySelectorAll<HTMLInputElement>("input[id^='AP']"),
  ].map((asking) => {
    const itemId = /^AP(\d{1,20})$/.exec(asking.id)?.[1];
    const row = [...grid.rows].find((row) => row.contains(asking));
    if (!itemId || !row)
      throw new Error("A captured item has no verifiable item UID.");
    const list = row.querySelector<HTMLInputElement>("#LP" + itemId);
    const statusNode = row.querySelector("#IS" + itemId);
    const itemLink = [...row.querySelectorAll("a[href]")].some((link) => {
      const href = link.getAttribute("href");
      return href === "/item/" + itemId || href === origin + "/item/" + itemId;
    });
    const title =
      row.cells[0] && visibleText(row.cells[0]).split("[wrong?]", 1)[0].trim();
    const statusText = statusNode && visibleText(statusNode);
    if (
      !title ||
      !itemLink ||
      !list ||
      !statusText ||
      !Object.prototype.hasOwnProperty.call(statuses, statusText)
    ) {
      throw new Error(
        "A captured item has an unsupported title, price, or status.",
      );
    }
    return {
      itemId,
      title,
      status: statuses[statusText as keyof typeof statuses],
      asking: asking.value,
      list: list.value,
    };
  });
  return {
    captured: { page, hasMore, rows },
    context,
    hasNextPage: targets.includes(String(page + 1)),
  };
}

export async function readInventoryCapture(
  file: File,
): Promise<InventoryCapture> {
  const pages = new Map<number, CapturedPage>();
  let context: string | undefined;
  const entries = comcPages(
    file,
    (url, { method }) =>
      url.origin + url.pathname === inventoryManagerUrl &&
      !url.search &&
      (method === "GET" || method === "POST"),
  );
  for await (const { html } of entries) {
    const parsed = parseInventoryPage(html);
    if (!parsed) continue;
    if (context !== undefined && context !== parsed.context) {
      throw new Error(
        "Keep the same COMC account, sorting, and page size throughout the capture.",
      );
    }
    context = parsed.context;
    const { captured } = parsed;
    const { page } = captured;
    const previous = pages.get(page);
    if (previous && JSON.stringify(previous) !== JSON.stringify(captured)) {
      throw new Error(
        "A page changed during the capture. Start a new capture and visit each page once.",
      );
    }
    pages.set(page, captured);
  }
  if (!pages.size)
    throw new Error(
      "This HAR has no signed-in COMC Inventory Manager responses.",
    );
  return { pages: [...pages.values()].sort((a, b) => a.page - b.page) };
}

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

export function parseRecentSalesPage(html: DocumentFragment | Document) {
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
  const sales = saleRows.map((row): SaleRow => {
    const date = /^(\w{3}) (\d{1,2}), (\d{4})$/.exec(
      visibleText(row.cells[0] ?? row),
    );
    const money = /^\$(\d{1,3}(?:,\d{3})+|\d+)\.(\d{2})$/.exec(
      visibleText(row.cells[3] ?? row),
    );
    const month = date ? months.indexOf(date[1]) + 1 : 0;
    if (!date || !money || !month)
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
    };
  });
  return { sales, pager };
}

export function selectedSalesPage(pager: Element): number {
  const numbers = [...pager.querySelectorAll("[aria-current='page'], span, b, strong")]
    .filter((node) => !node.closest("a"))
    .map(visibleText)
    .filter((text) => /^[1-9]\d{0,2}$/.test(text));
  const pages = [...new Set(numbers)];
  if (pages.length !== 1)
    throw new Error("Could not verify the current COMC Recent Sales page.");
  return Number(pages[0]);
}

export function nextSalesPageArgument(pager: Element, page: number): string | null {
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

function capturedSalesPostback(request: HarRequest): string | null {
  const parameters = new URLSearchParams(request.postData?.text ?? "");
  if (!parameters.has("__EVENTTARGET") && Array.isArray(request.postData?.params)) {
    for (const name of ["__EVENTTARGET", "__EVENTARGUMENT"]) {
      const value = request.postData.params.find((param) => param?.name === name)?.value;
      if (typeof value !== "string") continue;
      try {
        parameters.set(name, decodeURIComponent(value));
      } catch {
        return null;
      }
    }
  }
  const argument = parameters.get("__EVENTARGUMENT");
  return parameters.get("__EVENTTARGET") === salesPagerControl
    && argument && salesPageArgument.test(argument) ? argument : null;
}

export async function readSalesCapture(
  file: File,
): Promise<SalesObservation[]> {
  const cards = new Map<string, { sourceUrl: string; pages: Map<number, SaleRow[]> }>();
  const entries = comcPages(file, (url, request) =>
    comcSalesUrl(url) !== null &&
    (request.method === "GET" || (request.method === "POST" && capturedSalesPostback(request) !== null)),
  );
  for await (const { url, request, html } of entries) {
    const page = parseRecentSalesPage(html);
    if (!page?.sales.length) continue;
    const number = page.pager ? selectedSalesPage(page.pager) : 1;
    const requested = /^Page\$(\d+)$/.exec(capturedSalesPostback(request) ?? "");
    if (number > salesPageLimit || (requested && Number(requested[1]) !== number))
      throw new Error("COMC returned an unexpected Recent Sales page in the HAR.");

    const catalogId = url.pathname.split("/")[6];
    const card = cards.get(catalogId) ?? { sourceUrl: origin + url.pathname, pages: new Map() };
    const previous = card.pages.get(number);
    if (previous && JSON.stringify(previous) !== JSON.stringify(page.sales))
      throw new Error("A Recent Sales page changed during capture. Capture the pages again.");
    card.pages.set(number, page.sales);
    cards.set(catalogId, card);
  }
  if (!cards.size)
    throw new Error("This HAR has no completed Recent Sales rows from a COMC Hockey card.");

  return [...cards.values()].map(({ sourceUrl, pages }) => {
    const sales: SaleRow[] = [];
    for (let number = 1; number <= pages.size; number += 1) {
      const rows = pages.get(number);
      if (!rows)
        throw new Error("The HAR is missing a Recent Sales page. Capture the pages in order starting with page 1.");
      sales.push(...rows);
      if (sales.length > salesRowLimit)
        throw new Error("The Recent Sales table exceeds the 2,000-sale scan limit.");
    }
    return { sourceUrl, sales };
  });
}
