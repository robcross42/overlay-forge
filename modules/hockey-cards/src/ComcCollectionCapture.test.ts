// @vitest-environment jsdom
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { readFileSync } from "node:fs";

const source = readFileSync("src-tauri/src/comc_collection/capture.js", "utf8");
let invoke = vi.fn();
beforeEach(() => {
  vi.useFakeTimers();
  invoke = vi.fn().mockResolvedValue(undefined);
  Object.assign(window, { __TAURI_INTERNALS__: { invoke } });
  document.body.innerHTML = "";
});
afterEach(() => {
  vi.useRealTimers();
  document.body.innerHTML = "";
});
const extract = async (dashboard = false) => {
  new Function(
    source
      .replace("__SCAN__", '"synthetic-scan"')
      .replace("__PAGE__", dashboard ? "0" : "1")
      .replace("__DASHBOARD__", String(dashboard)),
  )();
  await vi.runAllTimersAsync();
  return JSON.parse(invoke.mock.calls[0][1].payload);
};
const fixture = () => {
  document.body.innerHTML = `<div id="userButton">Hello, synthetic!</div>
    <select id="ctl00_ContentPlaceHolder1_ddlPriceSettings"><option selected>All</option></select>
    <input id="ctl00_ContentPlaceHolder1_txtFilterResults" value="">
    <input id="ctl00_ContentPlaceHolder1_txtGoTo" value="1">
    <input name="password" value="synthetic-secret-never-log">
    <table id="ctl00_ContentPlaceHolder1_gvInventory"><tr><th>Item Info</th><th>Asking Price + S&amp;H = List Price</th></tr>
    <tr><td>Synthetic duplicate title #6/10 [wrong?]<a href="https://www.comc.com/item/1">1</a></td><td><input id="AP1" value="$14.50"><input id="LP1" value="$15.00"><span id="IS1">For Sale</span><button>Save</button></td></tr>
    <tr><td>Synthetic duplicate title #7/10 [wrong?]<a href="https://www.comc.com/item/2">2</a></td><td><input id="AP2" value="$0.00"><input id="LP2" value="$0.00"><span id="IS2">Ready to Ship</span><button>Save</button></td></tr>
    <tr><td><a href="javascript:__doPostBack('ctl00$ContentPlaceHolder1$gvInventory','Page$2')">2</a></td></tr></table>`;
  // jsdom has no layout-backed innerText; this fixture models visible text only.
  Object.defineProperty(document.body, "innerText", {
    get: () => document.body.textContent,
    configurable: true,
  });
  for (const cell of document.querySelectorAll("td, [id^='IS']"))
    Object.defineProperty(cell, "innerText", {
      get: () => cell.textContent,
      configurable: true,
    });
};
test("extracts observed owned-copy IDs, exact raw prices and the bounded pager without touching Save", async () => {
  fixture();
  const save = vi.fn();
  document.querySelector("button")!.addEventListener("click", save);
  const payload = await extract();
  expect(payload.rows).toHaveLength(2);
  expect(payload.rows[0]).toMatchObject({
    item_id: "1",
    asking: "$14.50",
    list: "$15.00",
    status: "For Sale",
  });
  expect(payload.rows[1]).toMatchObject({
    item_id: "2",
    status: "Ready to Ship",
  });
  expect(payload).toMatchObject({
    next: true,
    paging_supported: true,
    filter: "All",
    page: 1,
  });
  expect(JSON.stringify(payload)).not.toContain("synthetic-secret");
  expect(invoke).toHaveBeenCalledWith(
    "comc_collection_ingest",
    expect.any(Object),
  );
  expect(save).not.toHaveBeenCalled();
});

test("associates nested pricing-table controls with their outer inventory item row", async () => {
  fixture();
  const cell = document.querySelector("#AP1")!.parentElement!;
  cell.innerHTML = `<table><tbody><tr><td>${cell.innerHTML}</td></tr></tbody></table>`;
  Object.defineProperty(document.getElementById("IS1"), "innerText", {
    get: () => "For Sale",
    configurable: true,
  });
  const payload = await extract();
  expect(payload.rows[0]).toMatchObject({
    item_id: "1",
    asking: "$14.50",
    list: "$15.00",
  });
});
test("reads the visible listing state without including hidden alternative states", async () => {
  fixture();
  const state = document.getElementById("IS1")!;
  state.innerHTML = "<span>For Sale</span><span hidden>Not For Sale</span>";
  Object.defineProperty(state, "innerText", {
    get: () => "For Sale",
    configurable: true,
  });
  expect((await extract()).rows[0].status).toBe("For Sale");
});

test("treats an HTTP-200-style sign-in page as needing sign-in, not an empty collection", async () => {
  document.body.innerHTML = "<h1>Sign in</h1>";
  expect(await extract()).toMatchObject({ error: "needs_sign_in" });
});
test("flags conflicting currency and unsupported pagination instead of claiming completion", async () => {
  fixture();
  document.body.append(" CAD ");
  const link = document.querySelector('a[href^="javascript:"]')!;
  link.setAttribute(
    "href",
    "javascript:__doPostBack('ctl00$ContentPlaceHolder1$gvInventory','Page$Next')",
  );
  expect(await extract()).toMatchObject({
    currency_conflict: true,
    paging_supported: false,
  });
});
test("reads positive authenticated dashboard totals without retaining unrelated account data", async () => {
  document.body.innerHTML = `<div id="userButton">Hello, synthetic!</div><table><tr><td>Items in Inventory</td><td>2</td></tr><tr><td>Items For Sale</td><td>1</td></tr><tr><td>Items Not for Sale</td><td>1</td></tr><tr><td>Balance</td><td>synthetic-private</td></tr></table>`;
  Object.defineProperty(document.body, "innerText", {
    get: () => document.body.textContent,
    configurable: true,
  });
  const payload = await extract(true);
  expect(payload).toMatchObject({
    account: "synthetic",
    total: 2,
    for_sale: 1,
    not_for_sale: 1,
  });
  expect(JSON.stringify(payload)).not.toContain("synthetic-private");
});
