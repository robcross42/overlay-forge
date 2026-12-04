const origin = "https://www.comc.com";
const inventoryManagerUrl = origin + "/Manage/Inventory";
const formPrefix = "ctl00_ContentPlaceHolder1_";
const fieldPrefix = "ctl00$ContentPlaceHolder1$";
const pageLink =
  /^javascript:\s*__doPostBack\(\s*'ctl00\$ContentPlaceHolder1\$gvInventory'\s*,\s*'Page\$(\d+|First|Prev|Next|Last)'\s*\)\s*;?$/;
const statuses = {
  "For Sale": "forSale",
  "Not For Sale": "notForSale",
  "Ready to Ship": "readyToShip",
  "Asking Price Not Set": "unpriced",
};

function parseComcHtml(markup) {
  // A template keeps captured scripts, forms, and remote assets inert.
  const template = document.createElement("template");
  template.innerHTML = markup;
  return template.content;
}

function visibleText(element) {
  const copy = element.cloneNode(true);
  copy.querySelectorAll("br").forEach((br) => br.replaceWith(" "));
  copy.querySelectorAll("script, style").forEach((node) => node.remove());
  return (copy.textContent ?? "").replace(/\s+/g, " ").trim();
}

function parseInventoryPage(html) {
  const grid = html.getElementById(formPrefix + "gvInventory");
  if (!(grid instanceof HTMLTableElement)) return null;
  const account = html
    .getElementById("userButton")
    ?.textContent?.match(/Hello,\s*([^!]+)!/)?.[1]
    ?.trim();
  const filter = html.querySelector(
    "#" + formPrefix + "ddlPriceSettings",
  );
  const search = html.querySelector(
    "#" + formPrefix + "txtFilterResults",
  );
  const order = html.querySelector(
    "#" + formPrefix + "ddlOrderBy",
  );
  const pageSize = html.querySelector(
    "#" + formPrefix + "ddItems",
  );
  const pageNumber = html.querySelector(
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
  const pager = [...grid.rows]
    .filter((row) => row.classList.contains("listPageLinks"))
    .flatMap((row) => [...row.querySelectorAll("a[href]")])
    .map((link) => link.getAttribute("href")?.trim() ?? "")
    .filter((link) => link.includes("__doPostBack"));
  const targets = pager.map((link) => pageLink.exec(link)?.[1]);
  if (targets.some((target) => target === undefined)) {
    throw new Error(
      "COMC pagination changed. This capture could not be verified.",
    );
  }
  const hasMore = targets.some((target) => Number(target) > page || target === "Next" || target === "Last");
  const nextTarget = targets.includes(String(page + 1)) ? String(page + 1)
    : targets.find((target) => target === "Next");
  const ownedIds = new Set(links.flatMap((href) => {
    const match = /^(?:https:\/\/www\.comc\.com)?\/item\/(\d{1,20})$/.exec(href);
    return match ? [match[1]] : [];
  }));
  const rows = [...grid.querySelectorAll("input[id^='AP']")].map((asking) => {
    const itemId = /^AP(\d{1,20})$/.exec(asking.id)?.[1];
    const row = [...grid.rows].find((row) => row.contains(asking));
    if (!itemId || !row)
      throw new Error("A captured item has no verifiable item UID.");
    const list = row.querySelector("#LP" + itemId);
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
      status: statuses[statusText],
      asking: asking.value,
      list: list.value,
    };
  });
  if (rows.length !== ownedIds.size) {
    throw new Error("COMC returned inventory item links without matching rows.");
  }
  return {
    captured: { page, hasMore, rows },
    context,
    nextTarget,
    pageSize,
  };
}

const pageLimit = 25;

function inventoryPostBody(html, target, argument) {
  const form = html.getElementById("aspnetForm");
  const fields = new URLSearchParams();
  const names = [
    "__LASTFOCUS",
    "__VIEWSTATE",
    "__VIEWSTATEGENERATOR",
    "__VIEWSTATEENCRYPTED",
    "__EVENTVALIDATION",
    "ctl00$txtSearch",
    ...["txtFilterResults", "ddlPriceSettings", "ddlOrderBy", "txtGoTo", "ddItems"]
      .map((name) => fieldPrefix + name),
  ];
  for (const name of names) {
    const field = form?.elements.namedItem(name);
    if (field && typeof field.value === "string") fields.set(name, field.value);
  }
  if (!fields.get("__VIEWSTATE") || !fields.get("__EVENTVALIDATION")) {
    throw new Error("COMC did not return the form state needed for pagination.");
  }
  fields.set("__EVENTTARGET", fieldPrefix + target);
  fields.set("__EVENTARGUMENT", argument);
  return fields;
}

async function collectComcInventory(firstPage, allowPartial) {
  const messages = [];
  const pages = [];
  const ids = new Set();
  const signal = AbortSignal.timeout(90_000);
  try {
    if (location.origin !== new URL(inventoryManagerUrl).origin) {
      throw new Error("Switch to a www.comc.com tab to read your inventory.");
    }

    let body;
    let context;
    let increasePageSize = !allowPartial;
    for (let page = 1; page <= pageLimit; page += 1) {
      let html = page === 1 ? firstPage : undefined;
      if (!html) {
        const response = await fetch(inventoryManagerUrl, {
          method: body ? "POST" : "GET",
          credentials: "same-origin",
          redirect: "error",
          cache: "no-store",
          body,
          signal,
        });
        if (!response.ok)
          throw new Error("Page " + page + " returned HTTP " + response.status + ".");
        html = parseComcHtml(await response.text());
      }
      const parsed = parseInventoryPage(html);
      if (!parsed || parsed.captured.page !== page) {
        throw new Error("Expected signed-in Inventory Manager page " + page + ".");
      }
      // COMC's default page size can exceed the scan's page limit for larger inventories.
      if (increasePageSize && parsed.captured.hasMore && Number(parsed.pageSize.value) < 100
          && [...parsed.pageSize.options].some((option) => option.value === "100")) {
        body = inventoryPostBody(html, "ddItems", "");
        body.set(fieldPrefix + "ddItems", "100");
        increasePageSize = false;
        page -= 1;
        continue;
      }
      increasePageSize = false;
      if (context !== undefined && context !== parsed.context) {
        throw new Error("The COMC account, sort, or page size changed during the read.");
      }
      context = parsed.context;
      const { captured } = parsed;
      for (const { itemId } of captured.rows) {
        if (ids.has(itemId)) throw new Error("COMC repeated an item on page " + page + ".");
        ids.add(itemId);
      }
      pages.push(captured);
      messages.push("Page " + page + ": " + captured.rows.length + " items");
      if (!captured.hasMore) {
        if (!allowPartial && !ids.size)
          throw new Error("COMC returned no verifiable inventory cards. The previous snapshot is still available.");
        messages.push(ids.size + " unique items across " + pages.length + " pages.");
        return { messages, capture: { pages } };
      }
      if (!parsed.nextTarget) throw new Error("COMC did not provide the expected next page.");
      if (page < pageLimit) {
        body = inventoryPostBody(html, "gvInventory", "Page$" + parsed.nextTarget);
        await new Promise((resolve) => setTimeout(resolve, 700));
      }
    }
    throw new Error("Stopped at the " + pageLimit + "-page limit.");
  } catch (error) {
    const detail = error instanceof TypeError
      ? "COMC redirected or the request failed. Check that you are still signed in."
      : error.message;
    messages.push("Stopped after " + pages.length + " verified pages. " + detail);
    return {
      messages,
      capture: allowPartial && pages.length ? { pages } : undefined,
    };
  }
}

export { inventoryManagerUrl, parseComcHtml, parseInventoryPage, visibleText, collectComcInventory };
