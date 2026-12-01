import {
  comcRecentlyAddedHockey,
  readRecentlyAddedMarket,
} from "../../modules/hockey-cards/src/comcMarketCapture";

const watch = /^#overlay-forge-watch=([0-9a-f-]{36})$/.exec(location.hash);
const watchPath = /^\/Cards\/Hockey,sr,_RC_SN(?:,p([2-9]|10))?$/.exec(location.pathname);
if (watch && watchPath && location.origin === "https://www.comc.com" && !location.search) {
  const page = Number(watchPath[1] ?? 1);
  let message;
  try {
    const signedIn = /Hello,\s*[^!]+!/i.test(document.getElementById("userButton")?.textContent ?? "");
    if (!signedIn) throw new Error("COMC sign-in could not be verified.");
    const capture = readRecentlyAddedMarket(document);
    const nextPath = "/Cards/Hockey,sr,_RC_SN,p" + (page + 1);
    const next = page < 10 && Array.from(document.querySelectorAll("a[href]")).some((link) =>
      link.origin === location.origin && link.pathname === nextPath && !link.search && !link.hash);
    if (page < 10 && !next) throw new Error("COMC did not show a link to the next watch page.");
    message = { type: "watch-market-page", capture, next };
  } catch (error) {
    message = { type: "watch-market-page", error: error.message };
  }
  void chrome.runtime.sendMessage(message).catch(() => {});
}

const request = /^#overlay-forge-market-refresh=([0-9a-f-]{36})$/.exec(location.hash);
if (location.origin + location.pathname === comcRecentlyAddedHockey && request) {
  const requestId = request[1];
  let message;
  try {
    message = { type: "recent-market-capture", requestId, capture: readRecentlyAddedMarket(document) };
  } catch (error) {
    message = { type: "recent-market-capture", requestId, error: error.message };
  }
  void chrome.runtime.sendMessage(message).catch(() => {});
}
