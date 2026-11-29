import { useEffect, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

type Scan = {
  id: string;
  account: string | null;
  state: string;
  started_at: string;
  finished_at: string | null;
  items: number;
  pages: number;
  expected_count: number | null;
  coverage: string;
  baseline_id: string | null;
  message: string;
};
type Row = {
  item: {
    item_id: string;
    title: string;
    status: string;
    asking_cents: number | null;
    list_cents: number | null;
    observed_at: string;
    url: string;
  };
  kind: string;
  old_asking_cents?: number | null;
  old_list_cents?: number | null;
  new_list_cents?: number | null;
  new_asking_cents?: number | null;
  delta_cents?: number | null;
  old_status?: string | null;
  price_changed?: boolean;
  list_price_changed?: boolean;
  status_changed?: boolean;
  provisional: boolean;
};
type Snapshot = {
  legacy_ambiguous_records?: number;
  scans: Scan[];
  selected: Scan | null;
  rows: Row[];
  total: number;
  counts?: Record<string, number | null>;
  last_complete: string | null;
};
const usd = (value: number | null | undefined) =>
  value == null
    ? "—"
    : new Intl.NumberFormat("en-US", {
        style: "currency",
        currency: "USD",
      }).format(value / 100);
const active = (scan: Scan | null | undefined) =>
  !!scan && ["checking_session", "scanning", "validating"].includes(scan.state);

export function ComcCollectionSync() {
  const [data, setData] = useState<Snapshot>();
  const [selected, setSelected] = useState<string | null>(null);
  const [filter, setFilter] = useState("all");
  const [offset, setOffset] = useState(0);
  const [revision, setRevision] = useState(0);
  const [delay, setDelay] = useState(2);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  useEffect(() => {
    if (!isTauri()) return;
    let current = true;
    void invoke<Snapshot>("comc_collection_snapshot", {
      selected,
      filter,
      offset,
    })
      .then((value) => {
        if (current) setData(value);
      })
      .catch((e) => {
        if (current) setError(String(e));
      });
    return () => {
      current = false;
    };
  }, [selected, filter, offset, revision]);
  useEffect(() => {
    if (!isTauri()) return;
    const unsubscribe = listen("comc-collection-changed", () =>
      setRevision((r) => r + 1),
    );
    return () => {
      void unsubscribe.then((f) => f());
    };
  }, []);
  const action = async (command: string) => {
    setBusy(true);
    setError("");
    try {
      await invoke(
        command,
        command === "comc_collection_scan"
          ? { delaySeconds: delay }
          : undefined,
      );
      if (command === "comc_collection_scan") {
        setSelected(null);
        setOffset(0);
        setFilter("all");
      }
      setRevision((r) => r + 1);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };
  const scan = data?.selected;
  const running = active(data?.scans[0]);
  return (
    <section className="panel comc-workspace">
      <p>
        <strong>Read-only: no marketplace prices changed.</strong> Sign in
        yourself; requested scans run while the app is minimized. Closing the
        main app stops the scan.
      </p>
      <div className="compact-toolbar">
        <button
          disabled={busy || !isTauri()}
          onClick={() => void action("comc_collection_connect")}
        >
          Connect / sign in
        </button>
        <button
          disabled={busy || running || !isTauri()}
          onClick={() => void action("comc_collection_scan")}
        >
          Scan collection
        </button>
        <button
          disabled={busy || running || !isTauri()}
          onClick={() => void action("comc_collection_scan")}
        >
          Check for changes
        </button>
        <button
          disabled={busy || !running || !isTauri()}
          onClick={() => void action("comc_collection_cancel")}
        >
          Cancel
        </button>
        <button
          disabled={busy || !isTauri()}
          onClick={() => void action("comc_collection_connect")}
        >
          Show browser
        </button>
        <label>
          Page delay (seconds)
          <input
            type="number"
            min={1}
            max={10}
            value={delay}
            disabled={running}
            onChange={(e) => setDelay(Number(e.target.value))}
          />
        </label>
      </div>
      {error && (
        <p className="error" role="alert">
          {error}
        </p>
      )}
      {!!data?.legacy_ambiguous_records && (
        <p className="error">
          {data.legacy_ambiguous_records} legacy COMC price observations have
          ambiguous currency and need reconciliation. They are excluded from
          these USD baselines.
        </p>
      )}
      {scan ? (
        <>
          <p role="status">
            <strong>{scan.state.replaceAll("_", " ")}</strong> ·{" "}
            {scan.account || "Account not verified"} · {scan.pages} pages ·{" "}
            {scan.items} / {scan.expected_count ?? "?"} items
          </p>
          <p>
            Observation interval: {scan.started_at} →{" "}
            {scan.finished_at || "in progress"}. Currency: USD. {scan.message}
          </p>
          <p>
            Coverage: {scan.coverage}.{" "}
            {scan.baseline_id
              ? `Compared with complete scan ${scan.baseline_id}.`
              : scan.state === "complete"
                ? "First compatible complete baseline."
                : "No complete baseline committed for this observation."}
          </p>
          {!active(scan) && scan.state !== "complete" && (
            <p className="error">
              Provisional observations. This scan cannot replace a complete
              baseline or establish missing items.
            </p>
          )}
          <p>
            {data?.counts?.changed ?? 0} changed ·{" "}
            {data?.counts?.unchanged ?? 0} unchanged ·{" "}
            {data?.counts?.newly_observed ?? 0} newly observed ·{" "}
            {data?.counts?.no_longer_observed ?? 0} no longer observed
          </p>
        </>
      ) : (
        <p>
          No collection scans yet. Connect/sign in, then scan to establish a
          baseline.
        </p>
      )}
      <details>
        <summary>View scan history</summary>
        <label>
          Observation
          <select
            value={selected ?? ""}
            onChange={(e) => {
              setSelected(e.target.value || null);
              setOffset(0);
            }}
          >
            <option value="">Latest scan</option>
            {data?.scans.map((s) => (
              <option key={s.id} value={s.id}>
                {s.started_at} · {s.account || "unverified"} · {s.state} ·{" "}
                {s.items} items
              </option>
            ))}
          </select>
        </label>
        <p>
          History retains observation intervals. A scan interrupted by restart
          is never resumed into a mixed snapshot.
        </p>
      </details>
      <div className="compact-toolbar">
        <label>
          Inventory / changes
          <select
            value={filter}
            onChange={(e) => {
              setFilter(e.target.value);
              setOffset(0);
            }}
          >
            {[
              ["all", "All observations"],
              ["changed", "Changed"],
              ["unchanged", "Unchanged"],
              ["newly_observed", "Newly observed"],
              ["no_longer_observed", "Missing from complete coverage"],
              ["uncertain", "Provisional / uncertain"],
            ].map(([key, label]) => (
              <option key={key} value={key}>
                {label}
              </option>
            ))}
          </select>
        </label>
        <button
          disabled={offset === 0}
          onClick={() => setOffset((o) => Math.max(0, o - 100))}
        >
          Previous
        </button>
        <span>
          {data?.total
            ? `${offset + 1}–${Math.min(offset + 100, data.total)} of ${data.total}`
            : "0 items"}
        </span>
        <button
          disabled={offset + 100 >= (data?.total ?? 0)}
          onClick={() => setOffset((o) => o + 100)}
        >
          Next
        </button>
      </div>
      <div className="table-scroll">
        <table>
          <thead>
            <tr>
              <th>Owned item / source</th>
              <th>Observed state</th>
              <th>Asking price (USD)</th>
              <th>List price (USD)</th>
              <th>Comparison (USD)</th>
              <th>Observed at (UTC)</th>
            </tr>
          </thead>
          <tbody>
            {data?.rows.map((row) => (
              <tr key={row.item.item_id}>
                <td>
                  <button
                    className="link-button"
                    onClick={() =>
                      void invoke("research_open_url", {
                        url: row.item.url,
                      }).catch((e) => setError(String(e)))
                    }
                  >
                    {row.item.item_id}
                  </button>
                  <br />
                  {row.item.title}
                </td>
                <td>
                  {row.old_status && row.status_changed
                    ? `${row.old_status} → `
                    : ""}
                  {row.kind === "no_longer_observed"
                    ? `Not observed (previous: ${row.item.status})`
                    : row.item.status}
                </td>
                <td>{usd(row.item.asking_cents)}</td>
                <td>{usd(row.item.list_cents)}</td>
                <td>
                  {row.kind.replaceAll("_", " ")}
                  {row.price_changed && (
                    <div>
                      {usd(row.old_asking_cents)} → {usd(row.new_asking_cents)}{" "}
                      (
                      {row.delta_cents != null && row.delta_cents > 0
                        ? "+"
                        : ""}
                      {usd(row.delta_cents)})
                    </div>
                  )}
                  {row.list_price_changed && !row.price_changed && (
                    <div>
                      List: {usd(row.old_list_cents)} →{" "}
                      {usd(row.new_list_cents)}
                    </div>
                  )}
                  {row.provisional && <div>Provisional</div>}
                </td>
                <td>{row.item.observed_at}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <p>
        Asking price and list price are distinct. Missing means “no longer
        observed in this coverage”; it does not establish a sale or withdrawal.
        Legacy marketplace records remain separate and are not relabeled or
        overwritten.
      </p>
    </section>
  );
}
