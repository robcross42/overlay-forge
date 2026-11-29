import { useEffect, useRef, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { EpackAccount } from "./EpackAccount";
import {
  ProductAnalysis,
  ProductComparison,
  money,
  type ProductSummary,
  type ValueReport,
} from "./ProductValue";

type Price = {
  item_id: string;
  item_type: string;
  amount: number;
  currency: string;
  currency_source: string;
  availability?: { IsInStock?: boolean; QuantityAvailable?: number };
};
type Product = {
  product_id: string;
  title: string;
  available: boolean;
  last_observed: string;
  prices: Price[];
  odds_status: string;
};
type Progress = {
  discovered: number;
  processed: number;
  fetched: number;
  cached: number;
  odds_parsed: number;
  odds_review: number;
  odds_text: number;
  missing_odds: number;
  errors: number;
  status: string;
};
type Catalog = {
  products: Product[];
  runs: {
    id: number;
    started_at: string;
    status: string;
    result: Partial<Progress>;
  }[];
  errors: {
    run_id: number;
    product_id: string | null;
    error: { code: string; message: string };
  }[];
};
type OddsEntry = {
  category: string;
  numerator: number | null;
  denominator: number | null;
  odds_scope: string;
  scope_source?: string | null;
  guaranteed_quantity: number | null;
  print_run: number | null;
  raw_text: string;
  parse_status: string;
};
type Detail = {
  product_id: string;
  title: string;
  description: string;
  release_date: string | null;
  summary?: ProductSummary;
  last_observed: string;
  odds: {
    raw_content: string;
    normalized_text: string;
    parser_version: number;
    parse_status: string;
    entries: OddsEntry[];
  }[];
  price_history: {
    item_type: string;
    amount: number;
    currency: string;
    observed_at: string;
    snapshot_id: number;
  }[];
};
export function EpackCatalog() {
  const [catalog, setCatalog] = useState<Catalog>({
    products: [],
    runs: [],
    errors: [],
  });
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [comparing, setComparing] = useState(false);
  const [report, setReport] = useState<ValueReport>();
  const [progress, setProgress] = useState<Progress>();
  const [query, setQuery] = useState("");
  const [offset, setOffset] = useState(0);
  const [selected, setSelected] = useState<Detail>();
  const [loadingProduct, setLoadingProduct] = useState<string>();
  const [detailError, setDetailError] = useState<{
    id: string;
    message: string;
  }>();
  const detailPanel = useRef<HTMLElement>(null);
  const reportPanel = useRef<HTMLDivElement>(null);
  const detailButton = useRef<HTMLButtonElement | null>(null);
  const detailRequest = useRef(0);
  useEffect(() => {
    if (selected) {
      detailPanel.current?.focus({ preventScroll: true });
      detailPanel.current?.scrollIntoView({ block: "start" });
    }
  }, [selected?.product_id]);
  useEffect(() => {
    if (report) {
      reportPanel.current?.focus({ preventScroll: true });
      reportPanel.current?.scrollIntoView({ block: "start" });
    }
  }, [report]);
  const openProduct = async (id: string, button: HTMLButtonElement) => {
    const request = ++detailRequest.current;
    detailButton.current = button;
    setSelected(undefined);
    setDetailError(undefined);
    setLoadingProduct(id);
    try {
      const detail = await invoke<Detail>("epack_product", { id });
      if (request === detailRequest.current) setSelected(detail);
    } catch (e) {
      if (request === detailRequest.current)
        setDetailError({ id, message: String(e) });
    } finally {
      if (request === detailRequest.current) setLoadingProduct(undefined);
    }
  };
  const reload = async () => setCatalog(await invoke<Catalog>("epack_catalog"));
  useEffect(() => {
    if (!isTauri()) return;
    let active = true;
    void invoke<Catalog>("epack_catalog")
      .then((c) => {
        if (active) setCatalog(c);
      })
      .catch((e) => {
        if (active) setError(String(e));
      });
    const unsubscribe = listen<Progress>("epack-progress", (e) => {
      if (active) setProgress(e.payload);
    });
    return () => {
      active = false;
      ++detailRequest.current;
      void unsubscribe.then((f) => f());
    };
  }, []);
  const sync = async (mode: "stale" | "full" | "individual", id?: string) => {
    setBusy(true);
    setReport(undefined);
    setError("");
    setProgress(undefined);
    try {
      const result = await invoke<Progress>("epack_sync", {
        mode,
        id: id ?? null,
      });
      setProgress(result);
      await reload();
      if (selected)
        setSelected(
          await invoke<Detail>("epack_product", { id: selected.product_id }),
        );
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };
  const filtered = catalog.products.filter((p) =>
    p.title.toLowerCase().includes(query.toLowerCase()),
  );
  return (
    <section className="panel epack-catalog">
      <h2>Upper Deck hockey products</h2>
      <p>
        Official store listings, sealed-product prices and provider odds.
        Refresh contacts Upper Deck e-Pack over HTTPS. Catalog access requires
        no login.
      </p>
      <p>Your owned cards and front/back images are in e-Pack collection.</p>
      <EpackAccount />
      <div className="actions">
        <button
          disabled={busy || comparing || !isTauri()}
          onClick={() => void sync("stale")}
        >
          Sync Upper Deck Products
        </button>
        <button
          disabled={busy || comparing || !isTauri()}
          onClick={() => void sync("full")}
        >
          Force full refresh
        </button>
        <button
          disabled={!busy}
          onClick={() => {
            void invoke("epack_cancel").catch((e) => setError(String(e)));
          }}
        >
          Cancel sync
        </button>
        <button
          disabled={busy || comparing || !isTauri()}
          onClick={async () => {
            setComparing(true);
            setError("");
            try {
              setReport(await invoke<ValueReport>("epack_compare"));
            } catch (e) {
              setError(String(e));
            } finally {
              setComparing(false);
            }
          }}
        >
          {comparing ? "Generating comparison..." : "Generate value comparison"}
        </button>
      </div>
      <small>
        Default refresh skips details observed within 24 hours unless the odds
        parser has changed. Completed products stay saved after cancellation.
      </small>
      {error && (
        <p role="alert" className="error">
          {error}
        </p>
      )}
      {progress && (
        <div role="status" className="banner">
          {progress.status} · Discovered {progress.discovered} · Processed{" "}
          {progress.processed} / {progress.discovered} · Fetched{" "}
          {progress.fetched} · Cached {progress.cached} · Errors{" "}
          {progress.errors}
        </div>
      )}
      {report && (
        <div ref={reportPanel} tabIndex={-1}>
          <ProductComparison
            report={report}
            close={() => setReport(undefined)}
          />
        </div>
      )}
      <label>
        Search products
        <input
          value={query}
          onChange={(e) => {
            setQuery(e.target.value);
            setOffset(0);
          }}
        />
      </label>
      <p>
        {filtered.length} saved products. Availability reflects the last
        successful observation; older products are retained if absent from a
        later catalog.
      </p>
      <div className="table-wrap">
        <table>
          <thead>
            <tr>
              <th>Product</th>
              <th>Pack</th>
              <th>Box</th>
              <th>Case</th>
              <th>Last observed (UTC)</th>
              <th>Actions</th>
            </tr>
          </thead>
          <tbody>
            {filtered.slice(offset, offset + 25).map((p) => (
              <tr key={p.product_id}>
                <td>
                  <button
                    disabled={busy || loadingProduct === p.product_id}
                    onClick={(e) =>
                      void openProduct(p.product_id, e.currentTarget)
                    }
                  >
                    {p.title}
                  </button>
                  <br />
                  <small>
                    {p.available
                      ? "Available at last sync"
                      : "Unavailable at last sync"}
                  </small>
                  {p.prices
                    .filter(
                      (price) =>
                        !["PACK", "PACK WARS PACK", "BOX", "CASE"].includes(
                          price.item_type,
                        ),
                    )
                    .map((price) => (
                      <small key={price.item_id}>
                        <br />
                        {price.item_type}: {money(price)} -{" "}
                        {p.available &&
                        price.availability?.IsInStock &&
                        price.availability?.QuantityAvailable !== 0
                          ? "Available"
                          : "Unavailable"}
                      </small>
                    ))}
                </td>
                {["PACK", "BOX", "CASE"].map((kind) => (
                  <td key={kind}>
                    {p.prices.filter(
                      (price) =>
                        (price.item_type === "PACK WARS PACK"
                          ? "PACK"
                          : price.item_type) === kind,
                    ).length
                      ? p.prices
                          .filter(
                            (price) =>
                              (price.item_type === "PACK WARS PACK"
                                ? "PACK"
                                : price.item_type) === kind,
                          )
                          .map((price) => (
                            <div
                              key={price.item_id}
                              title={price.currency_source}
                            >
                              {money(price)}
                              <br />
                              <small>
                                {p.available &&
                                price.availability?.IsInStock === true &&
                                price.availability?.QuantityAvailable !== 0
                                  ? "Available"
                                  : "Unavailable"}
                              </small>
                            </div>
                          ))
                      : "Unavailable"}
                  </td>
                ))}
                <td>{p.last_observed}</td>
                <td>
                  <button
                    disabled={busy || loadingProduct === p.product_id}
                    onClick={(e) =>
                      void openProduct(p.product_id, e.currentTarget)
                    }
                  >
                    Details & odds
                  </button>
                  {loadingProduct === p.product_id && (
                    <p role="status">Loading details for {p.title}…</p>
                  )}
                  {detailError?.id === p.product_id && (
                    <p role="alert" className="error">
                      Could not load details: {detailError.message}
                    </p>
                  )}
                  <button
                    disabled={busy || comparing || !isTauri()}
                    onClick={() => void sync("individual", p.product_id)}
                  >
                    Refresh product
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <div className="actions">
        <button
          disabled={offset === 0}
          onClick={() => setOffset(Math.max(0, offset - 25))}
        >
          Previous products
        </button>
        <button
          disabled={offset + 25 >= filtered.length}
          onClick={() => setOffset(offset + 25)}
        >
          Next products
        </button>
      </div>
      {selected && (
        <section
          className="panel"
          ref={detailPanel}
          tabIndex={-1}
          aria-labelledby="epack-detail-title"
        >
          <div className="title-row">
            <h3 id="epack-detail-title">{selected.title}</h3>
            <button
              onClick={() => {
                ++detailRequest.current;
                setSelected(undefined);
                detailButton.current?.focus();
              }}
            >
              Close product
            </button>
          </div>
          <p>{selected.description}</p>
          {selected.summary ? (
            <ProductAnalysis
              summary={selected.summary}
              productId={selected.product_id}
              observed={selected.last_observed}
            />
          ) : (
            <p>
              Summary unavailable. Refresh this product to retrieve its contents
              and odds.
            </p>
          )}
        </section>
      )}
      <h3>Recent syncs</h3>
      {catalog.runs.map((run) => (
        <p key={run.id}>
          #{run.id} · {run.started_at} UTC · {run.status} · Fetched{" "}
          {run.result.fetched ?? 0} · Errors {run.result.errors ?? 0}
        </p>
      ))}
      {catalog.errors.map((e, i) => (
        <p className="error" key={i}>
          Run #{e.run_id}
          {e.product_id ? ` · ${e.product_id}` : ""}: {e.error.code} —{" "}
          {e.error.message}
        </p>
      ))}
    </section>
  );
}
