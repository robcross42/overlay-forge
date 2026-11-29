import { useEffect, useState } from "react";
import { comcRecentlyAddedHockey } from "./comcMarketCapture";
import "./comc-inventory.css";

type Sort = "recentlyAdded" | "hockey";
const marketPrice = new Intl.NumberFormat("en-US", {
  style: "currency",
  currency: "USD",
});

export type MarketPage = {
  capturedAt: string;
  hiddenCount: number;
  unknownCount: number;
  cards: {
    title: string;
    sourceUrl: string;
    copiesForSale: number | null;
    format: "fixedPrice" | "auction" | "unknown";
    askingCents: number | null;
  }[];
};

export type MarketTransport = (
  sort: Sort,
  hideAt: number | null,
  hideAuctions: boolean,
  minAsking: string,
) => Promise<MarketPage>;

export type MarketRefresh = () => Promise<number>;

export function ComcMarket({
  market,
  refreshMarket,
  onViewSales,
}: {
  market?: MarketTransport;
  refreshMarket?: MarketRefresh;
  onViewSales?: (url: string) => void;
}) {
  const [sort, setSort] = useState<Sort>("recentlyAdded");
  const [threshold, setThreshold] = useState("50");
  const [hideAuctions, setHideAuctions] = useState(true);
  const [minAsking, setMinAsking] = useState("1.00");
  const [marketPage, setMarketPage] = useState<MarketPage>();
  const [marketError, setMarketError] = useState("");
  const [refreshing, setRefreshing] = useState(false);
  const [refreshError, setRefreshError] = useState("");
  const [revision, setRevision] = useState(0);

  async function refresh() {
    if (!refreshMarket) return;
    setRefreshing(true);
    setRefreshError("");
    try {
      await refreshMarket();
      setSort("recentlyAdded");
      setRevision((value) => value + 1);
    } catch (error) {
      setRefreshError(
        error instanceof Error
          ? error.message
          : "Could not refresh the COMC market.",
      );
    } finally {
      setRefreshing(false);
    }
  }

  useEffect(() => {
    if (!market) return;
    const value = threshold.trim();
    const hideAt = value === "" ? null : Number(value);
    if (
      hideAt !== null &&
      (!/^\d+$/.test(value) ||
        !Number.isInteger(hideAt) ||
        hideAt < 1 ||
        hideAt > 1_000_000)
    ) {
      setMarketPage(undefined);
      setMarketError("Enter a whole-number threshold from 1 to 1,000,000.");
      return;
    }
    let active = true;
    setMarketPage(undefined);
    setMarketError("");
    void market(sort, hideAt, hideAuctions, minAsking).then(
      (result) => {
        if (active) setMarketPage(result);
      },
      (error: unknown) => {
        if (active)
          setMarketError(
            error instanceof Error
              ? error.message
              : "Could not load the captured market.",
          );
      },
    );
    return () => {
      active = false;
    };
  }, [market, sort, threshold, hideAuctions, minAsking, revision]);

  return (
    <section className="panel" aria-label="COMC Hockey market">
      <h2>Hockey market</h2>
      <div className="comc-inventory-actions">
        {refreshMarket && (
          <button
            type="button"
            disabled={refreshing}
            onClick={() => void refresh()}
          >
            {refreshing ? "Refreshing Market…" : "Refresh Market"}
          </button>
        )}
        <a href={comcRecentlyAddedHockey} target="_blank" rel="noreferrer">
          Open Recently Added on COMC
        </a>
      </div>
      {refreshError && <p role="alert">{refreshError}</p>}
      {market && (
        <>
          <div className="comc-inventory-filters">
            <label>
              Market sort
              <select
                value={sort}
                onChange={(event) => setSort(event.target.value as Sort)}
              >
                <option value="recentlyAdded">Recently Added</option>
                <option value="hockey">Default Hockey order</option>
              </select>
            </label>
            <label>
              Hide at this many copies or more
              <input
                type="number"
                min="1"
                max="1000000"
                step="1"
                value={threshold}
                onChange={(event) => setThreshold(event.target.value)}
              />
            </label>
            <label>
              <input
                type="checkbox"
                checked={hideAuctions}
                onChange={(event) => setHideAuctions(event.target.checked)}
              />
              Hide auctions (fixed price only)
            </label>
            <label>
              Minimum asking price (USD)
              <input
                inputMode="decimal"
                maxLength={11}
                value={minAsking}
                onChange={(event) => setMinAsking(event.target.value)}
              />
            </label>
          </div>
          {marketError && <p role="alert">{marketError}</p>}
          {!marketPage && !marketError && (
            <p role="status">Loading captured market…</p>
          )}
          {marketPage && (
            <>
              <p role="status">
                {marketPage.cards.length} shown · {marketPage.hiddenCount}{" "}
                hidden · {marketPage.unknownCount} with no displayed count
              </p>
              <p>
                Captured{" "}
                <time dateTime={marketPage.capturedAt}>
                  {new Date(marketPage.capturedAt).toLocaleString()}
                </time>
              </p>
              {marketPage.cards.length === 0 && (
                <p>No cards match this threshold.</p>
              )}
              {marketPage.cards.length > 0 && (
                <div
                  className="comc-inventory-table"
                  tabIndex={0}
                  aria-label="Captured market cards"
                >
                  <table>
                    <thead>
                      <tr>
                        <th scope="col">Card</th>
                        <th scope="col">Copies for sale</th>
                        <th scope="col">Lowest asking</th>
                        <th scope="col">Listing</th>
                        {onViewSales && <th scope="col">Sales</th>}
                      </tr>
                    </thead>
                    <tbody>
                      {marketPage.cards.map((entry) => (
                        <tr key={entry.sourceUrl}>
                          <th scope="row">
                            <a
                              href={entry.sourceUrl}
                              onClick={
                                onViewSales
                                  ? () => onViewSales(entry.sourceUrl)
                                  : undefined
                              }
                              target="_blank"
                              rel="noreferrer"
                            >
                              {entry.title}
                            </a>
                          </th>
                          <td>{entry.copiesForSale ?? "Unknown"}</td>
                          <td>
                            {entry.askingCents === null
                              ? "Unknown"
                              : marketPrice.format(entry.askingCents / 100)}
                          </td>
                          <td>
                            {entry.format === "fixedPrice"
                              ? "Fixed price"
                              : entry.format === "auction"
                                ? "Auction"
                                : "Unknown"}
                          </td>
                          {onViewSales && (
                            <td>
                              <button
                                type="button"
                                onClick={() => onViewSales(entry.sourceUrl)}
                              >
                                View sales
                              </button>
                            </td>
                          )}
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              )}
            </>
          )}
        </>
      )}
    </section>
  );
}
