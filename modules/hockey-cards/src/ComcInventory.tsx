import { useEffect, useState } from "react";
import "./comc-inventory.css";
import { ComcCaptureInput } from "./ComcCaptureInput";
import { inventoryManagerUrl, readInventoryCapture } from "./comcCapture";
import type { InventoryCapture, InventoryCaptureResult } from "./comcCapture";

type Status = "forSale" | "notForSale" | "unpriced" | "readyToShip";
type Sort =
  | "title"
  | "askingLow"
  | "askingHigh"
  | "listLow"
  | "listHigh"
  | "status"
  | "itemId";

type Filters = {
  text: string;
  year: string;
  status: Status | null;
  minAsking: string;
  maxAsking: string;
};

export type InventoryQuery = Filters & {
  sort: Sort;
  offset: number;
  snapshotId: string | null;
};

export type InventoryPage = {
  snapshotId: string | null;
  observedAt: string | null;
  owned: number;
  matched: number;
  partial?: boolean;
  capturedPages?: number;
  offset: number;
  pageSize: number;
  rows: {
    itemId: string;
    title: string;
    status: string;
    askingCents: number | null;
    listCents: number | null;
  }[];
};

export type InventoryTransport = (
  query: InventoryQuery,
) => Promise<InventoryPage>;

const emptyFilters: Filters = {
  text: "",
  year: "",
  status: null,
  minAsking: "",
  maxAsking: "",
};
const initialQuery: InventoryQuery = {
  ...emptyFilters,
  sort: "title",
  offset: 0,
  snapshotId: null,
};

const usd = new Intl.NumberFormat("en-US", {
  style: "currency",
  currency: "USD",
});
const price = (cents: number | null) =>
  cents === null ? "—" : usd.format(cents / 100);

export type InventoryCaptureTransport = (
  capture: InventoryCapture,
) => Promise<InventoryCaptureResult>;

export type InventoryRefresh = () => Promise<InventoryCaptureResult>;

export function ComcInventory({
  load,
  importCapture,
  refresh,
}: {
  load: InventoryTransport;
  importCapture?: InventoryCaptureTransport;
  refresh?: InventoryRefresh;
}) {
  const [filters, setFilters] = useState(emptyFilters);
  const [query, setQuery] = useState(initialQuery);
  const [page, setPage] = useState<InventoryPage>();
  const [error, setError] = useState("");
  const [refreshing, setRefreshing] = useState(false);
  const [refreshStatus, setRefreshStatus] = useState("");
  const [refreshError, setRefreshError] = useState("");

  useEffect(() => {
    let current = true;
    setPage(undefined);
    setError("");
    void load(query).then(
      (result) => {
        if (current) setPage(result);
      },
      (cause: unknown) => {
        if (current)
          setError(
            cause instanceof Error
              ? cause.message
              : typeof cause === "string"
                ? cause
                : "Saved COMC inventory could not be read.",
          );
      },
    );
    return () => {
      current = false;
    };
  }, [load, query]);

  function apply(next: Filters) {
    setQuery((previous) => ({
      ...previous,
      ...next,
      offset: 0,
      snapshotId: null,
    }));
  }

  function move(offset: number) {
    if (page?.snapshotId) {
      setQuery((previous) => ({
        ...previous,
        offset,
        snapshotId: page.snapshotId,
      }));
    }
  }

  async function refreshInventory() {
    if (!refresh || refreshing) return;
    setRefreshing(true);
    setRefreshStatus("Reading COMC Inventory Manager…");
    setRefreshError("");
    try {
      const result = await refresh();
      apply(filters);
      setRefreshStatus(`Saved ${result.items.toLocaleString()} cards across ${result.pages} page(s).`);
    } catch (cause) {
      setRefreshStatus("");
      setRefreshError(typeof cause === "string" ? cause
        : cause instanceof Error ? cause.message : "COMC inventory refresh could not finish.");
    } finally {
      setRefreshing(false);
    }
  }

  return (
    <section className="comc-inventory" aria-label="Saved COMC inventory">
      <h2>COMC inventory</h2>
      {refresh && <div>
        <button type="button" disabled={refreshing} onClick={() => void refreshInventory()}>
          Refresh COMC inventory
        </button>
        {refreshStatus && <p role="status">{refreshStatus}</p>}
        {refreshError && <p role="alert">{refreshError}</p>}
      </div>}
      {importCapture && (
        <div>
          <a href={inventoryManagerUrl} target="_blank" rel="noreferrer">
            Open COMC Inventory Manager
          </a>
          <p>
            In Brave DevTools, open Network and enable Preserve log. With All
            selected and search empty, visit each inventory page. Export a
            sanitized HAR and import it here.
          </p>
          <ComcCaptureInput
            label="Import inventory HAR"
            importFile={async (file) => {
              const result = await importCapture(
                await readInventoryCapture(file),
              );
              apply(filters);
              return (
                `Saved ${result.items.toLocaleString()} cards across ${result.pages} captured page(s).` +
                (result.partial
                  ? " Some inventory pages were missing. An existing complete snapshot takes priority."
                  : "")
              );
            }}
          />
        </div>
      )}
      <form
        className="comc-inventory-filters"
        onSubmit={(event) => {
          event.preventDefault();
          apply(filters);
        }}
      >
        <label>
          Card title or item ID
          <input
            type="search"
            maxLength={160}
            placeholder="e.g. McDavid Young Guns"
            value={filters.text}
            onChange={(event) =>
              setFilters({ ...filters, text: event.target.value })
            }
          />
        </label>
        <label>
          Year in title
          <input
            inputMode="numeric"
            maxLength={4}
            value={filters.year}
            onChange={(event) =>
              setFilters({ ...filters, year: event.target.value })
            }
          />
        </label>
        <label>
          Sale status
          <select
            value={filters.status ?? ""}
            onChange={(event) =>
              setFilters({
                ...filters,
                status: (event.target.value || null) as Filters["status"],
              })
            }
          >
            <option value="">All statuses</option>
            <option value="forSale">For Sale</option>
            <option value="notForSale">Not For Sale</option>
            <option value="unpriced">Asking Price Not Set</option>
            <option value="readyToShip">Ready to Ship</option>
          </select>
        </label>
        <label>
          Min. asking (USD)
          <input
            inputMode="decimal"
            maxLength={11}
            value={filters.minAsking}
            onChange={(event) =>
              setFilters({ ...filters, minAsking: event.target.value })
            }
          />
        </label>
        <label>
          Max. asking (USD)
          <input
            inputMode="decimal"
            maxLength={11}
            value={filters.maxAsking}
            onChange={(event) =>
              setFilters({ ...filters, maxAsking: event.target.value })
            }
          />
        </label>
        <div className="comc-inventory-actions">
          <button type="submit">Apply filters</button>
          <button
            type="button"
            onClick={() => {
              setFilters(emptyFilters);
              apply(emptyFilters);
            }}
          >
            Clear filters
          </button>
        </div>
      </form>
      <div className="comc-inventory-summary">
        <p role="status">
          {page?.snapshotId
            ? `${page.matched.toLocaleString()} matching · ${page.owned.toLocaleString()} ${page.partial ? "captured" : "owned"}`
            : error
              ? ""
              : page
                ? "No saved COMC inventory is available."
                : "Loading saved inventory…"}
        </p>
        <label>
          Sort by
          <select
            value={query.sort}
            onChange={(event) => {
              const sort = event.target.value as Sort;
              setQuery((previous) => ({
                ...previous,
                sort,
                offset: 0,
                snapshotId: null,
              }));
            }}
          >
            <option value="title">Card title</option>
            <option value="askingLow">Asking price, low to high</option>
            <option value="askingHigh">Asking price, high to low</option>
            <option value="listLow">List price, low to high</option>
            <option value="listHigh">List price, high to low</option>
            <option value="status">Sale status</option>
            <option value="itemId">Item ID</option>
          </select>
        </label>
      </div>
      {error && <p role="alert">{error}</p>}
      {!importCapture && page && !page.snapshotId && (
        <p>
          Inventory appears here when a complete saved snapshot becomes
          available. Live sync runs separately.
        </p>
      )}
      {page?.snapshotId && page.matched === 0 && (
        <p>No cards match these filters.</p>
      )}
      {page?.observedAt && (
        <p>
          {page.partial
            ? `Partial snapshot from ${page.capturedPages} page(s), saved `
            : "Snapshot saved "}
          <time dateTime={page.observedAt}>
            {new Date(page.observedAt).toLocaleString()}
          </time>
        </p>
      )}
      {!!page?.rows.length && (
        <div
          className="comc-inventory-table"
          tabIndex={0}
          aria-label="Inventory results"
        >
          <table>
            <thead>
              <tr>
                <th scope="col">Card</th>
                <th scope="col">Item ID</th>
                <th scope="col">Status</th>
                <th scope="col">Asking</th>
                <th scope="col">List</th>
              </tr>
            </thead>
            <tbody>
              {page.rows.map((row) => (
                <tr key={row.itemId}>
                  <th scope="row">{row.title}</th>
                  <td>{row.itemId}</td>
                  <td>{row.status}</td>
                  <td>{price(row.askingCents)}</td>
                  <td>{price(row.listCents)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
      {page && page.matched > page.pageSize && (
        <nav className="comc-inventory-actions" aria-label="Inventory pages">
          <button
            type="button"
            disabled={page.offset === 0}
            onClick={() => move(Math.max(0, page.offset - page.pageSize))}
          >
            Previous
          </button>
          <span>
            {page.offset + 1}–{page.offset + page.rows.length} of {page.matched}
          </span>
          <button
            type="button"
            disabled={page.offset + page.pageSize >= page.matched}
            onClick={() => move(page.offset + page.pageSize)}
          >
            Next
          </button>
        </nav>
      )}
    </section>
  );
}
