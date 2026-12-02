import {
  comcRecentlyAddedHockey,
  readRecentlyAddedMarket,
  readRecentlyAddedWatch,
} from "../../modules/hockey-cards/src/comcMarketCapture";

const watch = /^#overlay-forge-watch=([0-9a-f-]{36})$/.exec(location.hash);
const watchPath = /^\/Cards\/Hockey,sr,_RC_SN(?:,p([2-9]|10))?$/.exec(location.pathname);
if (watch && watchPath && location.origin === "https://www.comc.com" && !location.search) {
  const result = readRecentlyAddedWatch(document, location, Number(watchPath[1] ?? 1));
  const message = { type: "watch-market-page", ...result };
  if (result.needsSignIn) message.error = "Sign in to COMC in Brave.";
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
