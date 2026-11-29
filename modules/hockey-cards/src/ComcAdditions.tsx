import { useEffect, useMemo, useState } from "react";
import { DetailDialog } from "./DetailDialog";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { price } from "./EpackCollection";
export type ComcProduct = {
  product_id: string;
  condition: string;
  title: string;
  url: string;
  amount: number;
  currency: string;
  copies: number | null;
  first_seen: string;
  last_seen: string;
  watch_limit: number | null;
  watch_currency: string | null;
};
type MonitorSettings = {
  enabled: boolean;
  interval_minutes: number;
  currency: string | null;
  last_scan: string | null;
  status: string;
};
type Alert = {
  id: number;
  title: string;
  url: string;
  amount: number;
  currency: string;
  watch_limit: number;
  observed_at: string;
  notification_status: string;
};
type Snapshot = {
  settings: MonitorSettings;
  products: ComcProduct[];
  alerts: Alert[];
};
type History = {
  snapshots: {
    amount: number;
    currency: string;
    copies: number | null;
    observed_at: string;
  }[];
  research: {
    captured_history_points?: number | null;
    charts?: { field: string; values: (number | null)[] }[];
    observed_at: string;
    suggestions: { label: string; display_price: string }[];
    history_summaries: {
      condition: string;
      for_sale: string;
      sales_history_summary: string;
    }[];
  }[];
};
export function ComcWatchEditor({
  product,
  onChanged,
}: {
  product: ComcProduct;
  onChanged: () => void;
}) {
  const [amount, setAmount] = useState(
      product.watch_limit == null ? "" : (product.watch_limit / 100).toFixed(2),
    ),
    [currency, setCurrency] = useState(
      product.watch_currency || product.currency,
    ),
    [error, setError] = useState(""),
    [busy, setBusy] = useState(false),
    [notice, setNotice] = useState("");
  useEffect(() => {
    setAmount(
      product.watch_limit == null ? "" : (product.watch_limit / 100).toFixed(2),
    );
    setCurrency(product.watch_currency || product.currency);
  }, [
    product.product_id,
    product.condition,
    product.watch_limit,
    product.watch_currency,
    product.currency,
  ]);
  const save = async (remove: boolean) => {
    setBusy(true);
    setError("");
    setNotice("");
    try {
      await invoke("comc_watch", {
        product: product.product_id,
        condition: product.condition,
        amount: remove ? null : amount,
        currency,
      });
      onChanged();
      setNotice(remove ? "Watch removed." : "Watch saved.");
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <div>
      <form
        className="compact-toolbar"
        onSubmit={(e) => {
          e.preventDefault();
          void save(false);
        }}
      >
        <label>
          Maximum item price
          <input
            required
            inputMode="decimal"
            value={amount}
            onChange={(e) => setAmount(e.target.value)}
          />
        </label>
        <label>
          Watch currency
          <select
            value={currency}
            onChange={(e) => setCurrency(e.target.value)}
          >
            <option>USD</option>
            <option>CAD</option>
          </select>
        </label>
        <button disabled={busy || !amount}>Save watch</button>
        <button type="button" disabled={busy} onClick={() => void save(true)}>
          Remove watch
        </button>
      </form>
      <small>
        Product {product.product_id} · condition {product.condition}. Item price
        only; shipping and fees excluded.
      </small>
      {error && (
        <p className="error" role="alert">
          {error}
        </p>
      )}
      {notice && <p role="status">{notice}</p>}
    </div>
  );
}
export function ComcSettings() {
  const [enabled, setEnabled] = useState(false),
    [interval, setInterval] = useState(15),
    [notice, setNotice] = useState(""),
    [error, setError] = useState(""),
    [busy, setBusy] = useState(false);
  useEffect(() => {
    if (!isTauri()) return;
    void invoke<Snapshot>("comc_snapshot")
      .then((r) => {
        setEnabled(r.settings.enabled);
        setInterval(r.settings.interval_minutes);
      })
      .catch((e) => setError(String(e)));
  }, []);
  return (
    <section className="panel form">
      <h2>COMC monitoring</h2>
      <p>
        Monitoring runs while this app is open or minimized. Closing the app
        stops scans.
      </p>
      <div className="compact-toolbar">
        <button
          disabled={!isTauri()}
          onClick={() =>
            void invoke("comc_connect").catch((e) => setError(String(e)))
          }
        >
          Open COMC browser
        </button>
      </div>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          setBusy(true);
          setError("");
          void invoke("comc_settings", {
            enabled,
            intervalMinutes: interval,
          })
            .then(() => setNotice("Monitoring settings saved."))
            .catch((e) => setError(String(e)))
            .finally(() => setBusy(false));
        }}
      >
        <p>
          COMC source prices use USD automatically. Historical records retain
          their original currency.
        </p>
        <label>
          Scan interval (minutes)
          <input
            type="number"
            min={5}
            max={1440}
            value={interval}
            onChange={(e) => setInterval(Number(e.target.value))}
            required
          />
        </label>
        <label className="checkbox-label">
          <input
            type="checkbox"
            checked={enabled}
            onChange={(e) => setEnabled(e.target.checked)}
          />
          Monitor newest 1,000 hockey results
        </label>
        <button disabled={busy || !isTauri()}>Save monitoring settings</button>
      </form>
      {error && (
        <p className="error" role="alert">
          {error}
        </p>
      )}
      {notice && <p role="status">{notice}</p>}
      <small>
        Scans never request suggested pricing or history. Access challenges
        pause monitoring; reconnect and enable it again after resolving them.
      </small>
    </section>
  );
}
export function ComcAdditions({ visible = true }: { visible?: boolean }) {
  const [data, setData] = useState<Snapshot>(),
    [query, setQuery] = useState(""),
    [watchOnly, setWatchOnly] = useState(false),
    [sort, setSort] = useState("recent"),
    [page, setPage] = useState(0),
    [revision, setRevision] = useState(0),
    [error, setError] = useState(""),
    [notice, setNotice] = useState(""),
    [selected, setSelected] = useState<ComcProduct>(),
    [history, setHistory] = useState<History>(),
    [capture, setCapture] = useState(""),
    [captureFile, setCaptureFile] = useState(false),
    [confirmed, setConfirmed] = useState(false),
    [busy, setBusy] = useState(false);
  const changed = () => setRevision((v) => v + 1);
  useEffect(() => {
    if (!visible || !isTauri()) return;
    let active = true;
    void invoke<Snapshot>("comc_snapshot")
      .then((r) => {
        if (active) setData(r);
      })
      .catch((e) => {
        if (active) setError(String(e));
      });
    return () => {
      active = false;
    };
  }, [visible, revision]);
  useEffect(() => {
    const subscription = listen("comc-changed", changed);
    return () => {
      void subscription.then((f) => f());
    };
  }, []);
  useEffect(() => {
    if (!selected) return;
    let active = true;
    setHistory(undefined);
    void invoke<History>("comc_product_history", {
      product: selected.product_id,
      condition: selected.condition,
    })
      .then((r) => {
        if (active) setHistory(r);
      })
      .catch((e) => setError(String(e)));
    return () => {
      active = false;
    };
  }, [selected, revision]);
  const rows = useMemo(
    () =>
      (data?.products || [])
        .filter(
          (p) =>
            p.title.toLowerCase().includes(query.toLowerCase()) &&
            (!watchOnly || p.watch_limit != null),
        )
        .sort((a, b) =>
          sort === "name"
            ? a.title.localeCompare(b.title)
            : sort === "price"
              ? a.currency.localeCompare(b.currency) || a.amount - b.amount
              : b.first_seen.localeCompare(a.first_seen),
        ),
    [data, query, watchOnly, sort],
  );
  const lastPage = Math.max(0, Math.ceil(rows.length / 50) - 1),
    currentPage = Math.min(page, lastPage),
    shown = rows.slice(currentPage * 50, (currentPage + 1) * 50);
  const action = async (command: string, args?: Record<string, unknown>) => {
    setError("");
    setBusy(true);
    try {
      await invoke(command, args);
      changed();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };
  const open = (p: ComcProduct) =>
    void action("comc_open_product", {
      product: p.product_id,
      condition: p.condition,
    });
  return (
    <section className="panel comc-workspace">
      <div className="compact-toolbar">
        <input
          placeholder="Search COMC results…"
          aria-label="Search COMC results"
          value={query}
          onChange={(e) => {
            setQuery(e.target.value);
            setPage(0);
          }}
        />
        <button disabled={busy} onClick={() => void action("comc_connect")}>
          Connect / Open browser
        </button>
        <button
          disabled={busy || data?.settings.status.startsWith("Scanning")}
          onClick={() => void action("comc_scan")}
        >
          Scan now
        </button>
        <button onClick={() => void action("comc_pause")}>Pause</button>
        <label className="checkbox-label">
          <input
            type="checkbox"
            checked={watchOnly}
            onChange={(e) => {
              setWatchOnly(e.target.checked);
              setPage(0);
            }}
          />
          Watched
        </label>
        <select
          aria-label="Sort COMC results"
          value={sort}
          onChange={(e) => setSort(e.target.value)}
        >
          <option value="recent">First seen</option>
          <option value="name">Card</option>
          <option value="price">Price (by currency)</option>
        </select>
      </div>
      <p className="compact-status" role="status">
        {data?.settings.status || "Loading…"} ·{" "}
        {data?.settings.enabled
          ? `Monitoring every ${data.settings.interval_minutes} minutes`
          : "Monitoring off"}
      </p>
      <small>
        Grouped lowest available item prices · latest window of up to 1,000
        hockey results, including non-NHL cards · Last scan{" "}
        {data?.settings.last_scan || "never"} UTC
      </small>
      {error && (
        <p className="error" role="alert">
          {error}
        </p>
      )}
      {notice && <p role="status">{notice}</p>}
      <div className="table-scroll">
        <table className="dense-table">
          <thead>
            <tr>
              <th>Card</th>
              <th>Condition ID</th>
              <th>Lowest asking</th>
              <th>Copies</th>
              <th>First / last seen (UTC)</th>
              <th>Watch limit</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {shown.map((p) => (
              <tr key={`${p.product_id}:${p.condition}`}>
                <td>
                  <button
                    className="text-button"
                    onClick={() => {
                      setSelected(p);
                      setConfirmed(false);
                      setCapture("");
                      setCaptureFile(false);
                    }}
                  >
                    {p.title}
                  </button>
                </td>
                <td>{p.condition}</td>
                <td>{price(p.amount, p.currency)}</td>
                <td>{p.copies ?? "Unknown"}</td>
                <td>
                  {p.first_seen}
                  <small>{p.last_seen}</small>
                </td>
                <td>
                  {p.watch_limit == null
                    ? "—"
                    : price(p.watch_limit, p.watch_currency || p.currency)}
                </td>
                <td>
                  <button onClick={() => open(p)}>Open COMC</button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {!rows.length && (
        <p>
          No saved results. Open the COMC browser, confirm its currency in
          Settings, then scan.
        </p>
      )}
      <div className="compact-toolbar pagination">
        <button
          disabled={!currentPage}
          onClick={() => setPage(currentPage - 1)}
        >
          Previous
        </button>
        <span>
          {rows.length} saved products · Page {currentPage + 1}/{lastPage + 1}
        </span>
        <button
          disabled={currentPage >= lastPage}
          onClick={() => setPage(currentPage + 1)}
        >
          Next
        </button>
      </div>
      <details open={!!data?.alerts.length}>
        <summary>Deal alerts · {data?.alerts.length || 0}</summary>
        <table className="dense-table">
          <thead>
            <tr>
              <th>Card</th>
              <th>Price / your limit</th>
              <th>Observed (UTC)</th>
              <th>PC notification</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {data?.alerts.map((a) => (
              <tr key={a.id}>
                <td>{a.title}</td>
                <td>
                  {price(a.amount, a.currency)} /{" "}
                  {price(a.watch_limit, a.currency)}
                </td>
                <td>{a.observed_at}</td>
                <td>{a.notification_status}</td>
                <td>
                  <a
                    href={a.url}
                    onClick={(e) => {
                      e.preventDefault();
                      void invoke("research_open_url", { url: a.url }).catch(
                        (e) => setError(String(e)),
                      );
                    }}
                    target="_blank"
                    rel="noreferrer"
                  >
                    Open COMC
                  </a>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
        <small>
          Submitted means Windows accepted the notification request; delivery
          depends on your Windows notification settings. Purchases remain
          manual.
        </small>
      </details>
      {selected && (
        <DetailDialog
          title={selected.title}
          onClose={() => {
            setSelected(undefined);
            setCapture("");
          }}
        >
          <div className="compact-toolbar">
            <h2>{selected.title}</h2>
            <button
              onClick={() => {
                setSelected(undefined);
                setCapture("");
              }}
            >
              Close
            </button>
          </div>
          <ComcWatchEditor
            key={`${selected.product_id}:${selected.condition}`}
            product={
              data?.products.find(
                (p) =>
                  p.product_id === selected.product_id &&
                  p.condition === selected.condition,
              ) || selected
            }
            onChanged={changed}
          />
          <div className="compact-toolbar">
            <button onClick={() => open(selected)}>
              Open product / request prices manually
            </button>
          </div>
          <small>
            Opening a product pauses monitoring. Clicking Sales Data in COMC may
            consume a history point. The app never requests it automatically.
          </small>
          <details>
            <summary>Import suggested prices / history</summary>
            <label>
              COMC response JSON or HAR
              <input
                type="file"
                accept=".json,.har,application/json"
                onChange={(e) => {
                  const file = e.target.files?.[0];
                  if (!file) return;
                  if (file.size > 32 * 1024 * 1024) {
                    setError("Capture exceeds 32 MB.");
                    return;
                  }
                  void file
                    .text()
                    .then((text) => {
                      setCapture(text);
                      setCaptureFile(true);
                    })
                    .catch((e) => setError(String(e)));
                }}
              />
            </label>
            <textarea
              aria-label="Captured COMC JSON"
              rows={5}
              value={captureFile ? "" : capture}
              disabled={captureFile}
              onChange={(e) => setCapture(e.target.value)}
              placeholder="Paste the pricing/history JSON response, or select its HAR file."
            />
            {captureFile && (
              <div className="compact-toolbar">
                <small>
                  Capture file loaded; its contents are hidden and never saved
                  wholesale.
                </small>
                <button
                  onClick={() => {
                    setCapture("");
                    setCaptureFile(false);
                  }}
                >
                  Clear file
                </button>
              </div>
            )}
            <label className="checkbox-label">
              <input
                type="checkbox"
                checked={confirmed}
                onChange={(e) => setConfirmed(e.target.checked)}
              />
              I confirm this capture belongs to product {selected.product_id},
              condition {selected.condition}. Use a capture of one card only.
            </label>
            <button
              disabled={busy || !confirmed || !capture}
              onClick={async () => {
                setBusy(true);
                setError("");
                try {
                  const count = await invoke<number>("comc_research_import", {
                    product: selected.product_id,
                    condition: selected.condition,
                    text: capture,
                    confirmed,
                  });
                  setCapture("");
                  setCaptureFile(false);
                  setConfirmed(false);
                  setNotice(`Imported ${count} research responses.`);
                  changed();
                } catch (e) {
                  setError(String(e));
                } finally {
                  setBusy(false);
                }
              }}
            >
              Import response
            </button>
          </details>
          {history?.research.map((r, i) => (
            <details key={i} open={i === 0}>
              <summary>Imported COMC research · {r.observed_at} UTC</summary>
              {r.suggestions.map((s, i) => (
                <p key={i}>
                  {s.label}: {s.display_price}
                </p>
              ))}
              {r.captured_history_points != null && (
                <small>
                  History points shown in this capture:{" "}
                  {r.captured_history_points}
                </small>
              )}
              {!!r.charts?.length && (
                <details>
                  <summary>Captured chart series</summary>
                  {r.charts.map((chart, i) => (
                    <p key={i}>
                      {chart.field}:{" "}
                      {chart.values
                        .map((v) => (v == null ? "—" : String(v)))
                        .join(" · ")}
                    </p>
                  ))}
                  <small>
                    Captured series order; calendar dates are not inferred.
                  </small>
                </details>
              )}
              {r.history_summaries.map((s, i) => (
                <p key={i}>
                  {s.condition}: {s.for_sale} · {s.sales_history_summary}
                </p>
              ))}
              <small>
                Summary maxima are not individual sold-price ranges.
              </small>
            </details>
          ))}
          <details>
            <summary>Saved COMC price snapshots</summary>
            <table className="dense-table">
              <thead>
                <tr>
                  <th>Lowest price</th>
                  <th>Copies</th>
                  <th>Observed (UTC)</th>
                </tr>
              </thead>
              <tbody>
                {history?.snapshots.map((s, i) => (
                  <tr key={i}>
                    <td>{price(s.amount, s.currency)}</td>
                    <td>{s.copies}</td>
                    <td>{s.observed_at}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </details>
          {error && (
            <p role="alert" className="error">
              {error}
            </p>
          )}
        </DetailDialog>
      )}
    </section>
  );
}
