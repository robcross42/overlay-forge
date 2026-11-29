import React, { useEffect, useState } from "react";

import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { priceSummary, type PriceRun } from "./domain";
import {
  cents,
  emptyPosition,
  label,
  locations,
  money,
  type Item,
  type Position,
  type Snapshot,
} from "./domain";
import "./style.css";
import { Resale } from "./Resale";
import { Catalogue } from "./Catalogue";
import { EpackCollection } from "./EpackCollection";
import { EpackCatalog } from "./EpackCatalog";
import { Settings } from "./Settings";
import { ComcAdditions } from "./ComcAdditions";
import { ComcCollectionSync } from "./ComcCollectionSync";
const version = __APP_VERSION__;
declare const __APP_VERSION__: string;
type Detail = {
  observations: {
    id: number;
    amount: number;
    currency: string;
    provider: string;
    kind: string;
    reference: string;
    observed_on: string;
    excluded: number;
    exact_match: number;
  }[];
  estimates: {
    id: number;
    amount: number;
    currency: string;
    confidence: string;
    provenance: string;
    recorded_at: string;
    valid: number;
    evidence: string;
  }[];
  history: { id: number; data: Position; recorded_at: string }[];
};
export function App() {
  const [epackOpened, setEpackOpened] = useState(false);
  const [collectionOpened, setCollectionOpened] = useState(false);
  const [catalogueId, setCatalogueId] = useState<number>();
  const [tab, setTab] = useState("Collection"),
    [data, setData] = useState<Snapshot>(),
    [query, setQuery] = useState(""),
    [location, setLocation] = useState(""),
    [offset, setOffset] = useState(0),
    [error, setError] = useState(""),
    [notice, setNotice] = useState(""),
    [busy, setBusy] = useState(false),
    [pricing, setPricing] = useState(false),
    [progress, setProgress] = useState("");
  const [draft, setDraft] = useState<Position>(emptyPosition),
    [editing, setEditing] = useState<number | null>(null),
    [selected, setSelected] = useState<Item | null>(null),
    [details, setDetails] = useState<Detail>();
  const [csv, setCsv] = useState(""),
    [source, setSource] = useState("upper_deck_epack"),
    [preview, setPreview] = useState<{
      candidates: Position[];
      existing: number;
    }>();
  const [amount, setAmount] = useState(""),
    [currency, setCurrency] = useState("CAD"),
    [provider, setProvider] = useState("ebay"),
    [kind, setKind] = useState("sold"),
    [reference, setReference] = useState(""),
    [date, setDate] = useState(new Date().toISOString().slice(0, 10)),
    [exact, setExact] = useState(false);
  const refresh = async () => {
    const result = await invoke<Snapshot>("snapshot", {
      query,
      location,
      offset,
    });
    setData(result);
  };
  useEffect(() => {
    if (
      !isTauri() ||
      tab === "Collection" ||
      tab === "Sales & cash" ||
      tab === "Research catalogue" ||
      tab === "Historical e-Pack" ||
      tab === "Upper Deck products" ||
      tab === "Settings" ||
      tab === "COMC New Additions" ||
      tab === "COMC Collection Sync"
    )
      return;
    let active = true;
    const timer = setTimeout(() => {
      invoke<Snapshot>("snapshot", { query, location, offset })
        .then((v) => {
          if (active) setData(v);
        })
        .catch((e) => {
          if (active) setError(String(e));
        });
    }, 200);
    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, [query, location, offset, tab]);
  useEffect(() => {
    if (!isTauri()) return;
    const unsubscribe = listen<{ done: number; total: number }>(
      "price-progress",
      (e) => setProgress(`${e.payload.done} / ${e.payload.total}`),
    );
    return () => {
      void unsubscribe.then((f) => f());
    };
  }, []);
  const run = async (action: () => Promise<void>) => {
    setBusy(true);
    setError("");
    setNotice("");
    try {
      await action();
      await refresh();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };
  const inspect = async (item: Item) => {
    setSelected(item);
    setDetails(undefined);
    setAmount("");
    await run(async () =>
      setDetails(await invoke<Detail>("detail", { id: item.id })),
    );
  };
  const reloadDetail = async () => {
    if (selected)
      setDetails(await invoke<Detail>("detail", { id: selected.id }));
  };
  const cardField = (key: keyof Position["card"], value: unknown) =>
    setDraft({ ...draft, card: { ...draft.card, [key]: value } });
  const totals = (data?.totals ?? []).reduce<Record<string, number>>((a, t) => {
    a[t.currency] = (a[t.currency] ?? 0) + t.amount;
    return a;
  }, {});
  return (
    <div className="app">
      <aside>
        <div className="brand">
          <span className="crest">HC</span>
          <div>
            HOCKEY CARD<small>COMPANION</small>
          </div>
        </div>
        <div className="workspace">PERSONAL COLLECTION</div>
        <nav>
          {[
            "Collection",
            "Sales & cash",
            "Research catalogue",
            "COMC New Additions",
            "COMC Collection Sync",
            "Settings",
          ].map((t) => (
            <button
              key={t}
              className={tab === t ? "active" : ""}
              onClick={() => {
                setTab(t);
                setNotice("");
                setError("");
              }}
            >
              {t}
            </button>
          ))}
        </nav>
        <details className="secondary-nav">
          <summary>Inventory & tools</summary>
          {[
            "Historical e-Pack",
            "Manual inventory",
            "Add card",
            "Import",
            "Upper Deck products",
            "Manual pricing",
            "Data & backup",
          ].map((t) => (
            <button
              key={t}
              className={tab === t ? "active" : ""}
              onClick={() => {
                setTab(t);
                setError("");
                setNotice("");
                if (t === "Upper Deck products") setEpackOpened(true);
                if (t === "Historical e-Pack") setCollectionOpened(true);
                if (t === "Add card") {
                  setDraft(emptyPosition());
                  setEditing(null);
                }
              }}
            >
              {t}
            </button>
          ))}
        </details>
        <div className="sidebar-bottom">
          <span className="dot" /> Local collection
          <small>Windows desktop · {version}</small>
        </div>
      </aside>
      <main>
        <header>
          <div className="eyebrow">HOCKEY CARD COMPANION</div>
          <div className="title-row">
            <div>
              <h1>{tab}</h1>
            </div>
            {["Manual inventory", "Manual pricing"].includes(tab) && (
              <button
                className="primary"
                disabled={busy || !isTauri() || !data?.counts[0]?.positions}
                onClick={() =>
                  void run(async () => {
                    setPricing(true);
                    try {
                      const result = await invoke<PriceRun>("price_update");
                      setNotice(priceSummary(result));
                    } finally {
                      setPricing(false);
                      setProgress("");
                    }
                  })
                }
              >
                Recalculate saved sale evidence
              </button>
            )}
          </div>
        </header>
        {!isTauri() && (
          <div className="banner">
            Desktop connection required. Launch with{" "}
            <code>npm run desktop</code> to access your persistent collection.
          </div>
        )}
        {error && (
          <div className="error" role="alert">
            {error}
          </div>
        )}
        {notice && tab !== "Collection" && (
          <div className="banner" role="status">
            {notice}
          </div>
        )}
        {pricing && ["Manual inventory", "Manual pricing"].includes(tab) && (
          <div className="banner">
            Recalculating local evidence {progress}{" "}
            <button onClick={() => void invoke("cancel_price_update")}>
              Cancel update
            </button>
          </div>
        )}
        {["Manual inventory", "Manual pricing"].includes(tab) && (
          <section className="stats">
            <article>
              <span>MANUAL INVENTORY CARDS</span>
              <strong>{data?.counts[0]?.cards ?? 0}</strong>
              <small>
                {data?.counts[0]?.positions ?? 0} inventory positions
              </small>
            </article>
            <article>
              <span>ESTIMATED VALUE</span>
              <strong>
                {Object.entries(totals)
                  .map(([c, a]) => money(a, c))
                  .join(" · ") || "Not priced"}
              </strong>
              <small>Manual inventory · currencies kept separate</small>
            </article>
            <article>
              <span>NEEDS PRICING</span>
              <strong>{data?.counts[0]?.unpriced ?? 0}</strong>
              <small>Positions without a valid estimate</small>
            </article>
          </section>
        )}
        {tab === "Settings" && <Settings />}
        {tab === "COMC Collection Sync" && <ComcCollectionSync />}
        {(tab === "Collection" || tab === "Sales & cash") && (
          <Resale
            key={tab}
            view={tab === "Collection" ? "collection" : "cash"}
            onCatalogue={(id) => {
              setCatalogueId(id);
              setTab("Research catalogue");
            }}
          />
        )}
        {tab === "Research catalogue" && <Catalogue initialId={catalogueId} />}
        <div hidden={tab !== "COMC New Additions"}>
          <ComcAdditions visible={tab === "COMC New Additions"} />
        </div>
        {collectionOpened && (
          <div hidden={tab !== "Historical e-Pack"}>
            <p>
              Historical e-Pack snapshot. These records are separate from your
              active COMC and Authority inventory.
            </p>
            <EpackCollection
              visible={tab === "Historical e-Pack"}
              onSignIn={() => {
                setTab("Upper Deck products");
                setEpackOpened(true);
              }}
            />
          </div>
        )}
        {tab === "Manual inventory" && (
          <section className="panel">
            <div className="toolbar">
              <input
                aria-label="Search collection"
                placeholder="Search player, season, set, number, variant…"
                value={query}
                onChange={(e) => {
                  setQuery(e.target.value);
                  setOffset(0);
                }}
              />
              <select
                aria-label="Filter location"
                value={location}
                onChange={(e) => {
                  setLocation(e.target.value);
                  setOffset(0);
                }}
              >
                <option value="">All locations</option>
                {locations.map((l) => (
                  <option key={l} value={l}>
                    {label(l)}
                  </option>
                ))}
              </select>
              <button onClick={() => void run(refresh)} disabled={busy}>
                Refresh
              </button>
            </div>
            <table>
              <thead>
                <tr>
                  <th>CARD / SET</th>
                  <th>LOCATION</th>
                  <th>QTY</th>
                  <th>ESTIMATE / COPY</th>
                  <th>CONFIDENCE</th>
                </tr>
              </thead>
              <tbody>
                {data?.items.map((item) => (
                  <tr key={item.id}>
                    <td>
                      <button
                        className="card-link"
                        onClick={() => void inspect(item)}
                      >
                        {item.data.card.player}
                      </button>
                      <small>
                        {item.data.card.season} · {item.data.card.set_name} #
                        {item.data.card.card_number} {item.data.card.parallel}
                      </small>
                    </td>
                    <td>
                      <span className="pill">{label(item.data.location)}</span>
                      <small>{item.data.status}</small>
                    </td>
                    <td>{item.data.quantity}</td>
                    <td>{money(item.amount, item.currency)}</td>
                    <td>{item.confidence ?? "Needs review"}</td>
                  </tr>
                ))}
              </tbody>
            </table>
            {!data?.items.length && (
              <div className="empty">
                <div className="empty-icon">▤</div>
                <h2>Your collection starts here</h2>
                <p>
                  Add a card or import an e-Pack inventory file.
                  <br />
                  Your records and history stay on this computer.
                </p>
                <button onClick={() => setTab("Add card")}>
                  Add your first card
                </button>
              </div>
            )}
            <footer>
              <span>{data?.total ?? 0} matching positions · 50 per page</span>
              <button
                disabled={offset === 0}
                onClick={() => setOffset(Math.max(0, offset - 50))}
              >
                Previous
              </button>
              <button
                disabled={offset + 50 >= (data?.total ?? 0)}
                onClick={() => setOffset(offset + 50)}
              >
                Next
              </button>
            </footer>
          </section>
        )}
        {tab === "Add card" && (
          <form
            className="panel form"
            onSubmit={(e) => {
              e.preventDefault();
              void run(async () => {
                await invoke("save_position", { position: draft, id: editing });
                setNotice(
                  editing
                    ? "Card updated. History preserved."
                    : "Card added to your collection.",
                );
                setDraft(emptyPosition());
                setEditing(null);
                setSelected(null);
                setTab("Manual inventory");
              });
            }}
          >
            <h2>
              {editing ? `Edit inventory #${editing}` : "Identify your card"}
            </h2>
            <p>
              Use a separate position for each grade, serial number or location.
              List all players on multi-player cards.
            </p>
            <div className="fields">
              {(
                [
                  "player",
                  "team",
                  "season",
                  "manufacturer",
                  "brand",
                  "set_name",
                  "subset",
                  "card_number",
                  "parallel",
                ] as const
              ).map((k) => (
                <label key={k}>
                  {label(k)}
                  <input
                    required={[
                      "player",
                      "season",
                      "set_name",
                      "card_number",
                    ].includes(k)}
                    value={draft.card[k]}
                    onChange={(e) => cardField(k, e.target.value)}
                  />
                </label>
              ))}
              <label>
                Print run denominator
                <input
                  type="number"
                  min="1"
                  value={draft.card.print_run ?? ""}
                  onChange={(e) =>
                    cardField(
                      "print_run",
                      e.target.value ? Number(e.target.value) : null,
                    )
                  }
                />
              </label>
            </div>
            <div className="checks">
              {(
                [
                  "rookie",
                  "insert",
                  "autograph",
                  "memorabilia",
                  "patch",
                ] as const
              ).map((k) => (
                <label key={k}>
                  <input
                    type="checkbox"
                    checked={draft.card[k]}
                    onChange={(e) => cardField(k, e.target.checked)}
                  />
                  {label(k)}
                </label>
              ))}
            </div>
            <h2>Owned position</h2>
            <div className="fields">
              <label>
                Quantity
                <input
                  type="number"
                  min="1"
                  max="100000"
                  required
                  value={draft.quantity}
                  onChange={(e) =>
                    setDraft({ ...draft, quantity: Number(e.target.value) })
                  }
                />
              </label>
              <label>
                Serial numerator
                <input
                  type="number"
                  min="1"
                  value={draft.serial ?? ""}
                  onChange={(e) =>
                    setDraft({
                      ...draft,
                      serial: e.target.value ? Number(e.target.value) : null,
                    })
                  }
                />
              </label>
              {(["grading_company", "grade", "condition"] as const).map((k) => (
                <label key={k}>
                  {label(k)}
                  <input
                    value={draft[k]}
                    onChange={(e) =>
                      setDraft({ ...draft, [k]: e.target.value })
                    }
                  />
                </label>
              ))}
              <label>
                Location
                <select
                  value={draft.location}
                  onChange={(e) =>
                    setDraft({ ...draft, location: e.target.value })
                  }
                >
                  {locations.map((l) => (
                    <option key={l} value={l}>
                      {label(l)}
                    </option>
                  ))}
                </select>
              </label>
              <label>
                Ownership
                <select
                  value={draft.status}
                  onChange={(e) =>
                    setDraft({
                      ...draft,
                      status: e.target.value,
                      sale_amount:
                        e.target.value === "sold" ? draft.sale_amount : null,
                    })
                  }
                >
                  {["owned", "listed", "sold"].map((l) => (
                    <option key={l}>{l}</option>
                  ))}
                </select>
              </label>
              {draft.status === "sold" && (
                <>
                  <label>
                    Realized proceeds, whole position (cents)
                    <input
                      type="number"
                      min="0"
                      value={draft.sale_amount ?? ""}
                      onChange={(e) =>
                        setDraft({
                          ...draft,
                          sale_amount: e.target.value
                            ? Number(e.target.value)
                            : null,
                        })
                      }
                    />
                  </label>
                  <label>
                    Sale currency
                    <select
                      value={draft.sale_currency}
                      onChange={(e) =>
                        setDraft({ ...draft, sale_currency: e.target.value })
                      }
                    >
                      <option>CAD</option>
                      <option>USD</option>
                    </select>
                  </label>
                </>
              )}
            </div>
            <label>
              Notes
              <textarea
                value={draft.notes}
                onChange={(e) => setDraft({ ...draft, notes: e.target.value })}
              />
            </label>
            <button className="primary" disabled={busy || !isTauri()}>
              Save card
            </button>
          </form>
        )}
        {tab === "Import" && (
          <section className="panel form">
            <h2>Import collection records</h2>
            <p>
              User-supplied CSV · no e-Pack login or automatic synchronization.
              Prepare the documented columns from your collection. Keep source
              IDs stable between imports; existing IDs are skipped.
            </p>
            <label>
              Source
              <select
                value={source}
                onChange={(e) => {
                  setSource(e.target.value);
                  setPreview(undefined);
                }}
              >
                <option value="upper_deck_epack">Upper Deck e-Pack</option>
                <option value="csv">Other CSV</option>
              </select>
            </label>
            <p className="code">
              source_id,player,season,set_name,card_number,quantity,team,parallel
            </p>
            <label>
              Choose CSV (up to 5 MB)
              <input
                type="file"
                accept=".csv,text/csv"
                onChange={(e) => {
                  setPreview(undefined);
                  const f = e.target.files?.[0];
                  if (f) {
                    if (f.size > 5000000) {
                      setError("CSV exceeds 5 MB.");
                      return;
                    }
                    void f
                      .text()
                      .then(setCsv)
                      .catch((e) => setError(String(e)));
                  }
                }}
              />
            </label>
            <label>
              CSV content
              <textarea
                rows={9}
                value={csv}
                onChange={(e) => {
                  setCsv(e.target.value);
                  setPreview(undefined);
                }}
              />
            </label>
            <button
              disabled={busy || !csv || !isTauri()}
              onClick={() =>
                void run(async () =>
                  setPreview(
                    await invoke("import_preview", { text: csv, source }),
                  ),
                )
              }
            >
              Validate & preview
            </button>
            {preview && (
              <div className="preview">
                <h3>
                  {preview.candidates.length} rows · {preview.existing} already
                  imported
                </h3>
                <p>
                  {preview.candidates.length - preview.existing} new positions
                  will be added. This format supports basic identity fields; add
                  grades, serial numbers and other attributes through Edit after
                  import.
                </p>
                <ul>
                  {preview.candidates.slice(0, 8).map((p, i) => (
                    <li key={i}>
                      {p.quantity} × {p.card.player} · {p.card.season}{" "}
                      {p.card.set_name} #{p.card.card_number} {p.card.parallel}
                    </li>
                  ))}
                </ul>
                <button
                  className="primary"
                  disabled={busy}
                  onClick={() =>
                    void run(async () => {
                      const result = await invoke<{
                        added: number;
                        skipped: number;
                      }>("import_csv", {
                        text: csv,
                        source,
                      });
                      setNotice(
                        `${result.added} positions imported. ${result.skipped} existing records skipped.`,
                      );
                      setPreview(undefined);
                      setCsv("");
                    })
                  }
                >
                  Import validated file
                </button>
              </div>
            )}
          </section>
        )}
        {tab === "Manual pricing" && (
          <>
            <section className="panel form">
              <h2>Manual inventory estimates</h2>
              <p>
                Uses saved, confirmed sales from the past 90 days. Manual
                overrides take priority.
              </p>
              <button
                onClick={() => {
                  setTab("Collection");
                  setNotice("");
                }}
              >
                Open collection Buy It Now prices
              </button>
              <p>
                Open a card in Manual inventory to add observations or inspect
                its history.
              </p>
              <h3>Collection value by location</h3>
              {data?.totals.map((t) => (
                <p key={t.location + t.currency}>
                  {label(t.location)} — {money(t.amount, t.currency)} (
                  {t.priced_positions} priced positions)
                </p>
              ))}
              <h3>Realized proceeds</h3>
              {data?.proceeds.length ? (
                data.proceeds.map((t) => (
                  <p key={t.currency}>{money(t.amount, t.currency)}</p>
                ))
              ) : (
                <p>No realized proceeds recorded.</p>
              )}
            </section>
            <section className="panel form">
              <h2>Recent price attempts</h2>
              {data?.runs.length ? (
                data.runs.map((r) => (
                  <div key={r.id}>
                    <small>{r.recorded_at} UTC</small>
                    <p>{priceSummary(JSON.parse(r.result) as PriceRun)}</p>
                    {(JSON.parse(r.result) as PriceRun).failures?.map(
                      (failure, i) => (
                        <p key={i}>
                          Position {failure.position}: {failure.error}
                        </p>
                      ),
                    )}
                  </div>
                ))
              ) : (
                <p>No price updates yet.</p>
              )}
            </section>
          </>
        )}
        {epackOpened && (
          <div hidden={tab !== "Upper Deck products"}>
            <EpackCatalog />
          </div>
        )}
        {tab === "Data & backup" && (
          <section className="panel form">
            <h2>Your collection, on your computer</h2>
            <p>
              Inventory, source references, estimates and history are stored
              locally in SQLite. No collection information is sent to external
              services by this alpha.
            </p>
            <button
              disabled={busy || !isTauri()}
              onClick={() =>
                void run(async () =>
                  setNotice(
                    `Backup created: ${await invoke<string>("backup")}. Copy it to another drive for protection against disk failure.`,
                  ),
                )
              }
            >
              Create consistent database backup
            </button>
            <h3>Restore a backup</h3>
            <p>
              Close the app first. In{" "}
              <code>%APPDATA%\com.robcross42.hockeycardcompanion</code>,
              preserve the existing collection.sqlite3, then copy your backup as
              collection.sqlite3. Restart this version or newer. See
              docs/DATA_MODEL.md for exact steps.
            </p>
            <p>
              Backups contain your private collection. Keep them out of Git.
              Future scanners and provider adapters will use the same identity
              and inventory boundaries.
            </p>
          </section>
        )}
        {selected && (
          <div className="modal-backdrop">
            <section
              className="modal"
              role="dialog"
              aria-modal="true"
              aria-label="Card details"
            >
              <div className="title-row">
                <h2>{selected.data.card.player}</h2>
                <button onClick={() => setSelected(null)}>Close</button>
              </div>
              {error && (
                <div className="error" role="alert">
                  {error}
                </div>
              )}
              {notice && (
                <div className="banner" role="status">
                  {notice}
                </div>
              )}
              <p>
                {selected.data.card.season} {selected.data.card.set_name} #
                {selected.data.card.card_number} ·{" "}
                {selected.data.card.parallel || "Base"}
              </p>
              <p>
                Source: {label(selected.data.source)}{" "}
                {selected.data.source_id ?? ""} · {selected.data.quantity}{" "}
                copies
              </p>
              <button
                disabled={busy}
                onClick={() => {
                  setDraft(structuredClone(selected.data));
                  setEditing(selected.id);
                  setSelected(null);
                  setTab("Add card");
                }}
              >
                Edit card / location / sale
              </button>
              <h3>Add pricing evidence or override</h3>
              <div className="fields">
                <label>
                  Amount per copy
                  <input
                    value={amount}
                    onChange={(e) => setAmount(e.target.value)}
                    placeholder="0.00"
                  />
                </label>
                <label>
                  Currency
                  <select
                    value={currency}
                    onChange={(e) => setCurrency(e.target.value)}
                  >
                    <option>CAD</option>
                    <option>USD</option>
                  </select>
                </label>
                <label>
                  Marketplace
                  <select
                    value={provider}
                    onChange={(e) => setProvider(e.target.value)}
                  >
                    <option value="ebay">eBay</option>
                    <option value="comc">COMC</option>
                    <option value="manual">Other / manual</option>
                  </select>
                </label>
                <label>
                  Evidence type
                  <select
                    value={kind}
                    onChange={(e) => setKind(e.target.value)}
                  >
                    <option value="sold">Sold price</option>
                    <option value="asking">Asking price</option>
                  </select>
                </label>
                <label>
                  Observed date
                  <input
                    type="date"
                    value={date}
                    onChange={(e) => setDate(e.target.value)}
                  />
                </label>
                <label>
                  URL / reference / match notes
                  <input
                    value={reference}
                    onChange={(e) => setReference(e.target.value)}
                  />
                </label>
              </div>
              <label className="check">
                <input
                  type="checkbox"
                  checked={exact}
                  onChange={(e) => setExact(e.target.checked)}
                />
                I verified the identity, variant, grade and condition match
              </label>
              <p>
                Enter item price excluding shipping. Record shipping,
                auction/Buy It Now and condition details in reference notes
                where relevant.
              </p>
              <div className="actions">
                <button
                  disabled={busy}
                  onClick={() =>
                    void run(async () => {
                      await invoke("add_observation", {
                        id: selected.id,
                        observation: {
                          amount: cents(amount),
                          currency,
                          provider,
                          kind,
                          reference,
                          observed_on: date,
                          exact_match: exact,
                        },
                      });
                      await reloadDetail();
                      setNotice(
                        "Observation saved. Recalculate saved sale evidence in Manual inventory.",
                      );
                    })
                  }
                >
                  Save observation
                </button>
                <button
                  disabled={busy}
                  onClick={() =>
                    void run(async () => {
                      await invoke("override_value", {
                        id: selected.id,
                        amount: cents(amount),
                        currency,
                      });
                      await reloadDetail();
                    })
                  }
                >
                  Set manual estimate
                </button>
              </div>
              <h3>Price history</h3>
              {details?.estimates.map((e) => (
                <div className="history" key={e.id}>
                  <strong>{money(e.amount, e.currency)}</strong> ·{" "}
                  {e.provenance} · {e.confidence} ·{" "}
                  {e.valid ? "valid" : "invalid"}
                  <small>
                    {e.recorded_at} UTC · evidence IDs {e.evidence}
                  </small>
                  {e.valid === 1 && (
                    <button
                      disabled={busy}
                      onClick={() =>
                        void run(async () => {
                          await invoke("invalidate", {
                            kind: "estimate",
                            id: e.id,
                          });
                          await reloadDetail();
                        })
                      }
                    >
                      Invalidate estimate
                    </button>
                  )}
                </div>
              ))}
              <h3>Source observations</h3>
              {details?.observations.map((o) => (
                <div className="history" key={o.id}>
                  #{o.id} {money(o.amount, o.currency)} · {o.provider} ·{" "}
                  {o.kind} · {o.exact_match ? "exact" : "approximate"} ·{" "}
                  {o.excluded ? "excluded" : "included"}
                  <small>
                    {o.observed_on} · {o.reference}
                  </small>
                  {!o.excluded && (
                    <button
                      disabled={busy}
                      onClick={() =>
                        void run(async () => {
                          await invoke("invalidate", {
                            kind: "observation",
                            id: o.id,
                          });
                          await reloadDetail();
                        })
                      }
                    >
                      Exclude observation
                    </button>
                  )}
                </div>
              ))}
              <h3>Ownership / edit history</h3>
              {details?.history.map((h) => (
                <div className="history" key={h.id}>
                  {label(h.data.location)} · {h.data.status} · {h.data.quantity}{" "}
                  copies
                  <small>
                    {h.recorded_at} UTC · {h.data.notes}
                  </small>
                </div>
              ))}
            </section>
          </div>
        )}
      </main>
    </div>
  );
}
