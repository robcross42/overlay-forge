import { useEffect, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { DetailDialog } from "./DetailDialog";
import { CardResearch } from "./CardResearch";
import { RelatedResearch } from "./Catalogue";
import { money } from "./domain";
import { type CollectionCard } from "./EpackCollection";
import { HoldingEditor, ActivityEditor } from "./ResaleEditors";
import { InventoryImport } from "./ResaleImport";
import {
  type Holding,
  type Activity,
  type Snapshot,
  type Detail,
  type Historical,
  holdingName as name,
  platform,
  freshHolding,
  freshEvent,
} from "./resaleDomain";
export function Resale({
  view,
  onCatalogue,
}: {
  view: "collection" | "cash";
  onCatalogue: (id: number) => void;
}) {
  const [data, setData] = useState<Snapshot>({
    holdings: [],
    events: [],
    summaries: [],
  });
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const [busy, setBusy] = useState(false);
  const [query, setQuery] = useState("");
  const [marketplace, setMarketplace] = useState("");
  const [status, setStatus] = useState("");
  const [page, setPage] = useState(0);
  const [editing, setEditing] = useState<Holding>();
  const [activity, setActivity] = useState<Activity>();
  const [importing, setImporting] = useState(false);
  const [selected, setSelected] = useState<number>();
  const [detail, setDetail] = useState<Detail>();
  const [research, setResearch] = useState<{
    account: string;
    card: CollectionCard;
  }>();
  const [revision, setRevision] = useState(0);
  const [historyQuery, setHistoryQuery] = useState("");
  const [historyCandidates, setHistoryCandidates] = useState<Historical[]>([]);
  const [historyChoice, setHistoryChoice] = useState("");
  const [historyConfirmed, setHistoryConfirmed] = useState(false);
  const refresh = async () => {
    setData(await invoke<Snapshot>("resale_snapshot"));
    if (selected)
      setDetail(await invoke<Detail>("resale_detail", { id: selected }));
  };
  const run = async (fn: () => Promise<void>) => {
    setError("");
    setNotice("");
    setBusy(true);
    try {
      await fn();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };
  useEffect(() => {
    if (isTauri()) void run(refresh);
  }, [view]);
  useEffect(() => {
    if (selected) {
      setDetail(undefined);
      setHistoryCandidates([]);
      setHistoryChoice("");
      setHistoryConfirmed(false);
      void run(async () =>
        setDetail(await invoke<Detail>("resale_detail", { id: selected })),
      );
    }
  }, [selected]);
  useEffect(() => setPage(0), [query, marketplace, status, view]);
  const filtered = data.holdings.filter(
    (h) =>
      (!marketplace || h.marketplace === marketplace) &&
      (!status ||
        (status === "missing"
          ? !!h.missing_since
          : status === "sold_out"
            ? h.quantity === 0
            : h.listing_status === status && h.quantity > 0)) &&
      `${name(h)} ${h.item_id} ${h.purchase_group} ${h.card.team}`
        .toLowerCase()
        .includes(query.toLowerCase()),
  );
  const activities = data.events.filter(
    (e) =>
      (!marketplace || e.marketplace === marketplace) &&
      `${e.kind} ${e.reference} ${e.holding_name ?? ""}`
        .toLowerCase()
        .includes(query.toLowerCase()),
  );
  const latestBalances = data.events.filter(
    (e) =>
      e.kind === "balance" &&
      !data.events.some(
        (other) =>
          other.kind === "balance" &&
          other.marketplace === e.marketplace &&
          other.currency === e.currency &&
          (other.occurred_on > e.occurred_on ||
            (other.occurred_on === e.occurred_on &&
              (other.id ?? 0) > (e.id ?? 0))),
      ),
  );
  const saveActivity = async (event: Activity) =>
    run(async () => {
      await invoke("resale_save_event", { event });
      setActivity(undefined);
      await refresh();
      setNotice(
        "Activity saved. Marketplace balances remain manually observed.",
      );
    });
  const saveHolding = async (holding: Holding) =>
    run(async () => {
      await invoke("resale_save_holding", { holding });
      setEditing(undefined);
      await refresh();
      setNotice("Holding saved.");
    });
  const startActivity = (kind: string, h?: Holding) => {
    setError("");
    setActivity(freshEvent(kind, h));
  };
  const pagination = (count: number) => (
    <div className="compact-toolbar">
      <button disabled={page === 0} onClick={() => setPage((p) => p - 1)}>
        Previous
      </button>
      <span>Page {page + 1}</span>
      <button
        disabled={(page + 1) * 50 >= count}
        onClick={() => setPage((p) => p + 1)}
      >
        Next
      </button>
    </div>
  );
  return (
    <section className="panel resale-workspace">
      {error && (
        <p role="alert" className="error">
          {error}
        </p>
      )}
      {notice && <p role="status">{notice}</p>}
      <fieldset disabled={busy || !isTauri()} className="resale-controls">
        <div className="compact-toolbar">
          {view === "collection" ? (
            <>
              <button
                className="primary"
                onClick={() => {
                  setError("");
                  setEditing(freshHolding());
                }}
              >
                Add holding
              </button>
              <button
                onClick={() => {
                  setError("");
                  setImporting(true);
                }}
              >
                Import inventory
              </button>
            </>
          ) : (
            <>
              {["sale", "withdrawal", "balance"].map((kind) => (
                <button key={kind} onClick={() => startActivity(kind)}>
                  Record {kind}
                </button>
              ))}
            </>
          )}
          <button onClick={() => void run(refresh)}>Reload</button>
          <input
            aria-label="Search holdings or transactions"
            placeholder={
              view === "collection"
                ? "Search player, set, parallel, item or group"
                : "Search transaction or card"
            }
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
          <select
            aria-label="Marketplace filter"
            value={marketplace}
            onChange={(e) => setMarketplace(e.target.value)}
          >
            <option value="">Both marketplaces</option>
            <option value="comc">COMC</option>
            <option value="authority">The Authority</option>
          </select>
          {view === "collection" && (
            <select
              aria-label="Listing status filter"
              value={status}
              onChange={(e) => setStatus(e.target.value)}
            >
              <option value="">All holdings</option>
              {["listed", "unlisted", "unknown", "missing", "sold_out"].map(
                (s) => (
                  <option key={s} value={s}>
                    {s.replaceAll("_", " ")}
                  </option>
                ),
              )}
            </select>
          )}
        </div>
      </fieldset>
      {view === "collection" ? (
        <>
          <p>
            {filtered.length} holdings ·{" "}
            {filtered.reduce((n, h) => n + h.quantity, 0)} available cards
          </p>
          {data.holdings.length === 0 && (
            <p>
              Add or import your COMC and Authority inventory to start.
              Historical e-Pack records remain under Inventory & tools.
            </p>
          )}
          <div className="table-scroll">
            <table className="dense-table">
              <thead>
                <tr>
                  <th>Card / copy</th>
                  <th>Marketplace / item ID</th>
                  <th>Available</th>
                  <th>Listing</th>
                  <th>Asking per copy</th>
                  <th>Reconciled</th>
                  <th />
                </tr>
              </thead>
              <tbody>
                {filtered.slice(page * 50, page * 50 + 50).map((h) => (
                  <tr key={h.id}>
                    <td>
                      <button
                        className="link-button"
                        onClick={() => setSelected(h.id!)}
                      >
                        {name(h)}
                      </button>
                      <small>
                        {h.condition} {h.grading_company} {h.grade}
                        {h.serial !== null &&
                          ` · ${h.serial}/${h.card.print_run}`}
                      </small>
                    </td>
                    <td>
                      {platform(h.marketplace)}
                      <small>{h.item_id}</small>
                    </td>
                    <td>{h.quantity}</td>
                    <td>
                      {h.listing_status}
                      {h.missing_since && (
                        <strong className="error">
                          Missing · review required
                        </strong>
                      )}
                    </td>
                    <td>{money(h.asking_amount, h.currency)}</td>
                    <td>{h.reconciled_at}</td>
                    <td>
                      <button
                        onClick={() => {
                          setError("");
                          setEditing(h);
                        }}
                      >
                        Edit
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          {pagination(filtered.length)}
        </>
      ) : (
        <>
          <p>
            Sales, marketplace credit and cash received are separate. Currency
            totals are never combined.
          </p>
          <div className="stats">
            {data.summaries
              .filter((s) => !marketplace || s.marketplace === marketplace)
              .map((s) => (
                <article key={s.marketplace + s.currency + s.acquisition_kind}>
                  <h3>
                    {platform(s.marketplace)} · {s.currency} ·{" "}
                    {s.acquisition_kind.replaceAll("_", " ")}
                  </h3>
                  <p>Gross sales: {money(s.gross, s.currency)}</p>
                  <p>Sale charges: {money(s.fees, s.currency)}</p>
                  <p>Net sale proceeds: {money(s.net, s.currency)}</p>
                  <p>
                    Known-cost profit:{" "}
                    {s.known_cost_sales
                      ? money(s.profit_known, s.currency)
                      : "Unknown"}
                    <small>
                      {s.unknown_cost_sales} sales with unknown or
                      different-currency costs excluded
                    </small>
                  </p>
                  <p>
                    Withdrawal charges:{" "}
                    {money(s.withdrawal_charges, s.currency)}
                  </p>
                </article>
              ))}
          </div>
          <h3>Latest observed balances</h3>
          {latestBalances
            .filter((e) => !marketplace || e.marketplace === marketplace)
            .map((e) => (
              <article className="resale-balance" key={e.id}>
                <strong>
                  {platform(e.marketplace)} · {e.occurred_on}
                </strong>
                <p>
                  Total: {money(e.amount, e.currency)} · Available credit:{" "}
                  {money(e.balance_available, e.currency)} · Withdrawable:{" "}
                  {money(e.balance_withdrawable, e.currency)}
                </p>
                {e.marketplace === "authority" && (
                  <p>
                    Hold availability:{" "}
                    {e.estimated_available_on
                      ? `${e.estimated_available_on} (estimate; verified rule: ${e.hold_rule})`
                      : "Unknown · hold rule/start not verified"}
                  </p>
                )}
                <button
                  onClick={() => {
                    setError("");
                    setActivity(e);
                  }}
                >
                  Correct observation
                </button>
              </article>
            ))}
          {latestBalances.length === 0 && (
            <p>
              No balance observations. Authority’s reported 45-day wait has no
              confirmed start date or availability date.
            </p>
          )}
          <h3>Activity</h3>
          <div className="table-scroll">
            <table className="dense-table">
              <thead>
                <tr>
                  <th>Date / type</th>
                  <th>Marketplace / reference</th>
                  <th>Card / quantity</th>
                  <th>Status</th>
                  <th>Amount / net</th>
                  <th>Profit</th>
                  <th>CAD / cash receipt</th>
                  <th />
                </tr>
              </thead>
              <tbody>
                {activities.slice(page * 50, page * 50 + 50).map((e) => (
                  <tr key={e.id}>
                    <td>
                      {e.occurred_on}
                      <small>{e.kind}</small>
                    </td>
                    <td>
                      {platform(e.marketplace)}
                      <small>{e.reference}</small>
                    </td>
                    <td>
                      {e.holding_name ?? "Account activity"}
                      <small>{e.acquisition_kind?.replaceAll("_", " ")}</small>
                      {e.kind === "sale" && <small>{e.quantity} sold</small>}
                    </td>
                    <td>{e.status}</td>
                    <td>
                      {money(e.amount, e.currency)}
                      {["sale", "withdrawal"].includes(e.kind) && (
                        <small>Net: {money(e.net, e.currency)}</small>
                      )}
                    </td>
                    <td>
                      {e.kind === "sale"
                        ? e.profit === null
                          ? "Unknown cost / unmatched currency"
                          : money(e.profit, e.currency)
                        : "—"}
                    </td>
                    <td>
                      {e.cad_equivalent !== null && (
                        <span>
                          {money(e.cad_equivalent, "CAD")} · {e.cad_basis}
                        </span>
                      )}
                      {e.kind === "withdrawal" && e.status === "received" && (
                        <small>
                          Received{" "}
                          {money(e.received_amount, e.received_currency)} ·{" "}
                          {e.received_on}
                        </small>
                      )}
                    </td>
                    <td>
                      <button
                        onClick={() => {
                          setError("");
                          setActivity(e);
                        }}
                      >
                        Correct
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          {pagination(activities.length)}
        </>
      )}
      {selected && detail && !research && !editing && !activity && (
        <DetailDialog
          title={name(detail.holding)}
          onClose={() => setSelected(undefined)}
        >
          <div className="compact-toolbar">
            <h2>{name(detail.holding)}</h2>
            <button onClick={() => setSelected(undefined)}>Close</button>
          </div>
          {error && (
            <p className="error" role="alert">
              {error}
            </p>
          )}
          <p>
            {platform(detail.holding.marketplace)} · {detail.holding.item_id} ·{" "}
            {detail.holding.quantity} available · {detail.holding.condition}{" "}
            {detail.holding.grading_company} {detail.holding.grade}
          </p>
          <p>
            Acquisition: {detail.holding.acquisition_kind.replaceAll("_", " ")}{" "}
            · {detail.holding.acquired_on || "date unknown"} ·{" "}
            {detail.holding.purchase_group || "no purchase group"} · cost per
            copy:{" "}
            {detail.holding.acquisition_unit_cost === null
              ? "Unknown"
              : money(
                  detail.holding.acquisition_unit_cost,
                  detail.holding.acquisition_currency,
                )}
          </p>
          <p>{detail.holding.notes}</p>
          <RelatedResearch holdingId={selected} onOpen={onCatalogue} />
          <div className="compact-toolbar">
            <button onClick={() => setEditing(detail.holding)}>
              Edit holding
            </button>
            {["listing", "offer", "sale"].map((kind) => (
              <button
                key={kind}
                onClick={() => startActivity(kind, detail.holding)}
              >
                Record {kind}
              </button>
            ))}
            <button
              onClick={() =>
                setResearch({
                  account: "holdings",
                  card: {
                    ...detail.research_card,
                    pricing: {
                      fixed: [],
                      auction: [],
                      sold: [],
                      fixed_at: null,
                      auction_at: null,
                    },
                  },
                })
              }
            >
              Research this card
            </button>
            {detail.holding.url && (
              <button
                onClick={() =>
                  void run(async () => {
                    await invoke("research_open_url", {
                      url: detail.holding.url,
                    });
                  })
                }
              >
                Open marketplace item
              </button>
            )}
          </div>
          <h3>Listings and transactions</h3>
          {data.events
            .filter((e) => e.holding_id === selected)
            .map((e) => (
              <div className="history" key={e.id}>
                {e.occurred_on} · {e.kind} · {e.status} ·{" "}
                {money(e.amount, e.currency)}
                {e.kind === "sale" && ` · ${e.quantity} sold`}
                <button onClick={() => setActivity(e)}>Correct</button>
                {e.charges.map((c, i) => (
                  <small key={i}>
                    {c.label}: {money(c.amount, e.currency)}
                  </small>
                ))}
              </div>
            ))}
          <details>
            <summary>Link historical e-Pack research</summary>
            <p>
              Confirm exact card, parallel and condition. Historical evidence
              stays at its original source and is not copied or added to current
              ranges.
            </p>
            <input
              aria-label="Search historical cards"
              value={historyQuery}
              onChange={(e) => setHistoryQuery(e.target.value)}
            />
            <button
              onClick={() =>
                void run(async () => {
                  setHistoryCandidates(
                    await invoke("resale_history_candidates", {
                      query: historyQuery,
                    }),
                  );
                })
              }
            >
              Find historical cards
            </button>
            <select
              value={historyChoice}
              onChange={(e) => {
                setHistoryChoice(e.target.value);
                setHistoryConfirmed(false);
              }}
            >
              <option value="">Choose exact historical card</option>
              {historyCandidates.map((c, i) => (
                <option key={c.account + c.template} value={String(i)}>
                  {c.card.display_name} · {c.card.display_details} ·{" "}
                  {c.card.insert_name} · {c.template}
                </option>
              ))}
            </select>
            <label>
              <input
                type="checkbox"
                checked={historyConfirmed}
                onChange={(e) => setHistoryConfirmed(e.target.checked)}
              />
              I confirmed the exact card/parallel and condition.
            </label>
            <button
              disabled={!historyConfirmed || historyChoice === ""}
              onClick={() =>
                void run(async () => {
                  const c = historyCandidates[Number(historyChoice)];
                  await invoke("resale_link_history", {
                    id: selected,
                    account: c.account,
                    template: c.template,
                    confirmed: historyConfirmed,
                  });
                  setHistoryConfirmed(false);
                  await refresh();
                })
              }
            >
              Link historical research
            </button>
          </details>
          {detail.links.map((l) => (
            <button
              key={l.account + l.template}
              onClick={() =>
                setResearch({
                  account: l.account,
                  card: {
                    ...l.card,
                    pricing: {
                      fixed: [],
                      auction: [],
                      sold: [],
                      fixed_at: null,
                      auction_at: null,
                    },
                  },
                })
              }
            >
              Open linked historical research · {l.card.display_name} ·{" "}
              {l.template}
            </button>
          ))}
          {detail.research_versions.length > 0 && (
            <details>
              <summary>Research before identity corrections</summary>
              {detail.research_versions.map((card) => (
                <button
                  key={card.template_id}
                  onClick={() =>
                    setResearch({
                      account: "holdings",
                      card: {
                        ...card,
                        pricing: {
                          fixed: [],
                          auction: [],
                          sold: [],
                          fixed_at: null,
                          auction_at: null,
                        },
                      },
                    })
                  }
                >
                  {card.display_details} · {card.insert_name} ·{" "}
                  {card.template_id}
                </button>
              ))}
            </details>
          )}
          <details>
            <summary>Saved edit and reconciliation history</summary>
            {detail.history.map((h, i) => (
              <div className="history" key={i}>
                <strong>
                  {h.recorded_at} · {h.entity}
                </strong>
                <pre>{JSON.stringify(h.data, null, 2)}</pre>
              </div>
            ))}
          </details>
        </DetailDialog>
      )}
      {editing && (
        <HoldingEditor
          key={editing.id ?? "new"}
          initial={editing}
          busy={busy}
          error={error}
          onClose={() => setEditing(undefined)}
          onSave={saveHolding}
        />
      )}
      {activity && (
        <ActivityEditor
          key={`${activity.kind}-${activity.id ?? "new"}`}
          initial={activity}
          holdings={data.holdings}
          busy={busy}
          error={error}
          onClose={() => setActivity(undefined)}
          onSave={saveActivity}
        />
      )}
      {importing && (
        <InventoryImport
          busy={busy}
          error={error}
          run={run}
          onClose={() => setImporting(false)}
          onCommit={async () => {
            await refresh();
            setImporting(false);
            setNotice("Import committed. Review any missing holdings.");
          }}
        />
      )}
      {research && (
        <CardResearch
          externalError={error}
          account={research.account}
          card={research.card}
          revision={revision}
          onClose={() => setResearch(undefined)}
          scanBusy={busy}
          onChanged={() => setRevision((r) => r + 1)}
          onRefresh={() =>
            run(async () => {
              await invoke("research_scan", {
                account: research.account,
                templates: [research.card.template_id],
              });
              setRevision((r) => r + 1);
            })
          }
        />
      )}
    </section>
  );
}
