import { useEffect, useMemo, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { CardImageViewer } from "./CardImageViewer";
import { ImportBuyNow } from "./ImportBuyNow";
import { CardResearch } from "./CardResearch";
export type Range = {
  currency: string;
  min: number;
  max: number;
  count: number;
};
export type CollectionCard = {
  template_id: string;
  display_name: string | null;
  player_name: string | null;
  display_details: string | null;
  insert_name: string | null;
  card_number: string | null;
  owned: number;
  front_image_url: string | null;
  back_image_url: string | null;
  pricing: {
    fixed: Range[];
    auction: Range[];
    sold: Range[];
    fixed_at: string | null;
    auction_at: string | null;
  };
};
export const cardName = (c: CollectionCard) =>
  c.display_name || c.player_name || "Unnamed card";
export const price = (n: number, currency: string) =>
  `${currency} ${(n / 100).toFixed(2)}`;
export function PriceRange({ values }: { values: Range[] }) {
  return values.length ? (
    <>
      {values.map((v) => (
        <span className="price-range" key={v.currency}>
          {price(v.min, v.currency)}
          {v.max !== v.min ? ` – ${(v.max / 100).toFixed(2)}` : ""}
          <small>
            {v.count} comparable{v.count === 1 ? "" : "s"}
          </small>
        </span>
      ))}
    </>
  ) : (
    <span className="muted">No evidence</span>
  );
}
export function Artwork({
  card,
  account,
  onOpen,
  detailed = false,
}: {
  card: CollectionCard;
  account: string;
  onOpen?: () => void;
  detailed?: boolean;
}) {
  const [side, setSide] = useState<"front" | "back">("front"),
    [image, setImage] = useState<string>(),
    [loading, setLoading] = useState(false),
    [zoom, setZoom] = useState(false);
  useEffect(() => {
    let active = true;
    setImage(undefined);
    setLoading(true);
    void invoke<{ data_url: string }>("epack_collection_image", {
      account,
      template: card.template_id,
      side,
    })
      .then((r) => {
        if (active) setImage(r.data_url);
      })
      .catch(() => {})
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, [account, card.template_id, side]);
  return (
    <div className="artwork">
      <button
        className="artwork-image"
        aria-label={`Open ${cardName(card)} ${side}`}
        onClick={() => (detailed ? setZoom(true) : onOpen?.())}
      >
        {image ? (
          <img
            src={image}
            alt={`${cardName(card)} · ${side}`}
            onError={() => setImage(undefined)}
          />
        ) : (
          <span>{loading ? "Loading…" : "Image unavailable"}</span>
        )}
      </button>
      <button
        className="artwork-flip"
        onClick={() => setSide(side === "front" ? "back" : "front")}
        aria-label={`Flip ${cardName(card)}`}
      >
        ↻
      </button>
      {zoom && (
        <CardImageViewer
          name={cardName(card)}
          side={side}
          image={image}
          loading={loading}
          onFlip={() => setSide(side === "front" ? "back" : "front")}
          onClose={() => setZoom(false)}
          onImageError={() => setImage(undefined)}
        />
      )}
    </div>
  );
}
type Snapshot = {
  total_owned?: number;
  account_key: string | null;
  cards: CollectionCard[];
  last_sync?: string | null;
};
export function EpackCollection({
  onSignIn,
  visible = true,
}: {
  onSignIn: () => void;
  visible?: boolean;
}) {
  const [data, setData] = useState<Snapshot>({ account_key: null, cards: [] }),
    [query, setQuery] = useState(""),
    [view, setView] = useState<"list" | "cards">("list"),
    [sort, setSort] = useState("name"),
    [descending, setDescending] = useState(false),
    [page, setPage] = useState(0),
    [selection, setSelection] = useState<Set<string>>(new Set()),
    [selected, setSelected] = useState<CollectionCard>(),
    [revision, setRevision] = useState(0);
  const [busy, setBusy] = useState(false),
    [scanBusy, setScanBusy] = useState(false),
    [imageBusy, setImageBusy] = useState(false),
    [error, setError] = useState(""),
    [notice, setNotice] = useState(""),
    [progress, setProgress] = useState<{ processed: number; total: number }>(),
    [importOpen, setImportOpen] = useState(false),
    [authenticated, setAuthenticated] = useState(false);
  useEffect(() => setSelection(new Set()), [data.account_key]);
  useEffect(() => {
    if (!visible || !isTauri()) return;
    let active = true;
    const timer = setTimeout(() => {
      void invoke<Snapshot>("research_collection", { query })
        .then((r) => {
          if (active) {
            setData(r);
            setError("");
          }
        })
        .catch((e) => {
          if (active) setError(String(e));
        });
      void invoke<{ authenticated: boolean }>("epack_auth_status")
        .then((r) => {
          if (active) setAuthenticated(r.authenticated);
        })
        .catch(() => {});
    }, 200);
    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, [visible, query, revision]);
  useEffect(() => {
    const subscriptions = [
      listen<{ processed: number; total: number }>("market-progress", (e) =>
        setProgress(e.payload),
      ),
      listen<{ status: string; templates: number }>(
        "epack-collection-progress",
        (e) =>
          setNotice(`${e.payload.status} · ${e.payload.templates} templates`),
      ),
      listen<{ status: string; processed: number; total: number }>(
        "epack-image-progress",
        (e) =>
          setNotice(
            `Images: ${e.payload.status} · ${e.payload.processed}/${e.payload.total}`,
          ),
      ),
    ];
    return () =>
      subscriptions.forEach((p) => {
        void p.then((f) => f());
      });
  }, []);
  const rows = useMemo(
    () =>
      [...data.cards].sort((a, b) => {
        let value = 0;
        if (sort === "name") value = cardName(a).localeCompare(cardName(b));
        else if (sort === "owned") value = a.owned - b.owned;
        else if (sort === "updated")
          value = (a.pricing.fixed_at || "").localeCompare(
            b.pricing.fixed_at || "",
          );
        else {
          const field = sort as "fixed" | "auction" | "sold";
          const av = a.pricing[field].find((v) => v.currency === "USD")?.min;
          const bv = b.pricing[field].find((v) => v.currency === "USD")?.min;
          value =
            av == null && bv == null
              ? 0
              : av == null
                ? 1
                : bv == null
                  ? -1
                  : av - bv;
        }
        return descending ? -value : value;
      }),
    [data.cards, sort, descending],
  );
  const pageSize = view === "list" ? 50 : 24,
    lastPage = Math.max(0, Math.ceil(rows.length / pageSize) - 1),
    currentPage = Math.min(page, lastPage),
    shown = rows.slice(currentPage * pageSize, (currentPage + 1) * pageSize);
  const changed = () => setRevision((v) => v + 1);
  const action = async (command: string, args?: Record<string, unknown>) => {
    setBusy(true);
    setError("");
    try {
      await invoke(command, args);
      changed();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };
  const refresh = async (templates: string[] | null) => {
    if (!data.account_key) return;
    setError("");
    try {
      const status = await invoke<{ ebay_configured: boolean }>(
        "market_status",
      );
      if (!status.ebay_configured) {
        setImportOpen(true);
        return;
      }
      setScanBusy(true);
      setProgress(undefined);
      setNotice(
        `Refreshing ${templates ? templates.length : data.total_owned || 0} cards · Buy It Now and auctions`,
      );
      const r = await invoke<{
        processed: number;
        total: number;
        cancelled: boolean;
      }>("research_scan", { account: data.account_key, templates });
      setProgress(r);
      setNotice(
        r.cancelled
          ? "Refresh cancelled; completed results retained."
          : "Pricing refresh complete.",
      );
      changed();
    } catch (e) {
      setError(String(e));
      changed();
    } finally {
      setScanBusy(false);
    }
  };
  const toggle = (id: string) =>
    setSelection((old) => {
      const next = new Set(old);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  return (
    <section className="panel collection-workspace">
      <div className="compact-toolbar">
        <input
          aria-label="Search collection"
          placeholder="Search collection…"
          value={query}
          onChange={(e) => {
            setQuery(e.target.value);
            setPage(0);
          }}
        />
        <div className="segmented" aria-label="Collection view">
          <button
            aria-pressed={view === "list"}
            onClick={() => {
              setView("list");
              setPage(0);
            }}
          >
            List
          </button>
          <button
            aria-pressed={view === "cards"}
            onClick={() => {
              setView("cards");
              setPage(0);
            }}
          >
            Cards
          </button>
        </div>
        <button
          disabled={busy || scanBusy}
          onClick={() =>
            authenticated ? void action("epack_collection_sync") : onSignIn()
          }
        >
          {authenticated ? "Sync collection" : "Sign in to e-Pack"}
        </button>
        <button
          disabled={!selection.size || scanBusy || busy}
          onClick={() => void refresh([...selection])}
        >
          Refresh selected ({selection.size})
        </button>
        <button
          disabled={!data.account_key || scanBusy || busy}
          onClick={() => void refresh(null)}
        >
          Refresh all ({data.total_owned || 0})
        </button>
        <details className="toolbar-menu">
          <summary>More</summary>
          <div>
            <button
              disabled={!data.account_key || imageBusy}
              onClick={async () => {
                setImageBusy(true);
                await action("epack_cache_collection_images", {
                  account: data.account_key,
                });
                setImageBusy(false);
              }}
            >
              Download images
            </button>
            <button
              disabled={!data.account_key}
              onClick={() =>
                void invoke<string>("export_search_list", {
                  account: data.account_key,
                  query,
                })
                  .then((path) => setNotice(`Saved: ${path}`))
                  .catch((e) => setError(String(e)))
              }
            >
              Export search list
            </button>
            <button onClick={() => setSelection(new Set())}>
              Clear selection
            </button>
          </div>
        </details>
      </div>
      <div className="compact-toolbar secondary-toolbar">
        <span>
          {rows.length} card types · {rows.reduce((n, c) => n + c.owned, 0)}{" "}
          copies
        </span>
        <label>
          Sort{" "}
          <select value={sort} onChange={(e) => setSort(e.target.value)}>
            <option value="name">Card</option>
            <option value="owned">Quantity</option>
            <option value="fixed">Buy It Now (USD)</option>
            <option value="auction">Auction (USD)</option>
            <option value="sold">Sold (USD)</option>
            <option value="updated">Refreshed</option>
          </select>
        </label>
        <button
          aria-label="Reverse sort order"
          onClick={() => setDescending((v) => !v)}
        >
          {descending ? "Descending" : "Ascending"}
        </button>
        {scanBusy && (
          <button onClick={() => void invoke("cancel_price_update")}>
            Cancel prices
          </button>
        )}
        {busy && (
          <button onClick={() => void invoke("epack_collection_cancel")}>
            Cancel sync
          </button>
        )}
        {imageBusy && (
          <button onClick={() => void invoke("epack_cancel_collection_images")}>
            Cancel images
          </button>
        )}
      </div>
      {error && (
        <p className="error" role="alert">
          {error}
        </p>
      )}
      {notice && (
        <p className="compact-status" role="status">
          {notice}
        </p>
      )}
      {progress && (
        <p className="compact-status">
          Pricing: {progress.processed}/{progress.total} cards
        </p>
      )}
      <small>
        Item prices exclude shipping/tax. Auction prices are bids or starts;
        sold evidence covers 90 days. USD and CAD stay separate.
      </small>
      {!rows.length && (
        <p>
          {data.account_key
            ? "No matching owned cards."
            : "Sign in and sync your e-Pack collection."}
        </p>
      )}
      {view === "list" ? (
        <div className="table-scroll">
          <table className="dense-table">
            <thead>
              <tr>
                <th>
                  <input
                    type="checkbox"
                    aria-label="Select visible cards"
                    checked={
                      shown.length > 0 &&
                      shown.every((c) => selection.has(c.template_id))
                    }
                    onChange={(e) =>
                      setSelection((old) => {
                        const next = new Set(old);
                        shown.forEach((c) =>
                          e.target.checked
                            ? next.add(c.template_id)
                            : next.delete(c.template_id),
                        );
                        return next;
                      })
                    }
                  />
                </th>
                <th>Card</th>
                <th>Qty</th>
                <th>Buy It Now</th>
                <th>Auction bid/start</th>
                <th>Sold · 90 days</th>
                <th>Last refresh (UTC)</th>
              </tr>
            </thead>
            <tbody>
              {shown.map((card) => (
                <tr key={card.template_id}>
                  <td>
                    <input
                      type="checkbox"
                      aria-label={`Select ${cardName(card)}`}
                      checked={selection.has(card.template_id)}
                      onChange={() => toggle(card.template_id)}
                    />
                  </td>
                  <td>
                    <button
                      className="text-button"
                      onClick={() => setSelected(card)}
                    >
                      {cardName(card)}
                    </button>
                    <small>
                      {card.display_details || card.insert_name}
                      {card.card_number ? ` · #${card.card_number}` : ""}
                    </small>
                  </td>
                  <td>{card.owned}</td>
                  <td>
                    <PriceRange values={card.pricing.fixed} />
                  </td>
                  <td>
                    <PriceRange values={card.pricing.auction} />
                  </td>
                  <td>
                    <PriceRange values={card.pricing.sold} />
                  </td>
                  <td>
                    {card.pricing.fixed_at || "Never"}
                    {card.pricing.auction_at &&
                      card.pricing.auction_at !== card.pricing.fixed_at && (
                        <small>Auction {card.pricing.auction_at}</small>
                      )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      ) : (
        <div className="image-only-grid">
          {shown.map((card) => (
            <Artwork
              key={card.template_id}
              card={card}
              account={data.account_key!}
              onOpen={() => setSelected(card)}
            />
          ))}
        </div>
      )}
      <div className="compact-toolbar pagination">
        <button
          disabled={currentPage === 0}
          onClick={() => setPage(currentPage - 1)}
        >
          Previous
        </button>
        <span>
          Page {currentPage + 1} / {lastPage + 1}
        </span>
        <button
          disabled={currentPage >= lastPage}
          onClick={() => setPage(currentPage + 1)}
        >
          Next
        </button>
      </div>
      {selected && data.account_key && (
        <CardResearch
          card={selected}
          account={data.account_key}
          revision={revision}
          onClose={() => setSelected(undefined)}
          onChanged={changed}
          onRefresh={() => refresh([selected.template_id])}
          scanBusy={scanBusy}
        />
      )}
      {importOpen && data.account_key && (
        <ImportBuyNow
          account={data.account_key}
          onClose={() => setImportOpen(false)}
          onImported={(r) => {
            setNotice(`Imported ${r.updated} cards`);
            setImportOpen(false);
            changed();
          }}
        />
      )}
    </section>
  );
}
