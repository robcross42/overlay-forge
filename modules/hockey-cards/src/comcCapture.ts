import {
  nextSalesPageArgument,
  parseRecentSalesPage,
  salesPageArgument,
  salesPageLimit,
  salesPagerControl,
  salesRowLimit,
  selectedSalesPage,
} from "./comcRecentSales.mjs";
import {
  inventoryManagerUrl,
  parseComcHtml,
  parseInventoryPage,
  type InventoryCapture,
  type CapturedPage,
} from "./comcInventoryCapture.mjs";
export { inventoryManagerUrl, parseComcHtml, parseInventoryPage };
export type { InventoryCapture };
import { comcSalesUrl } from "./comcMarketParser.mjs";
export { comcSalesUrl };
import type { SaleRow } from "./ComcSalesHistory";

const origin = "https://www.comc.com";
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
        throw new Error("The Recent Sales table exceeds the 20,000-sale scan limit.");
    }
    return { sourceUrl, sales };
  });
}
