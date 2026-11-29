import { useEffect, useState } from "react";
import { DetailDialog } from "./DetailDialog";
import { invoke } from "@tauri-apps/api/core";
import {
  Artwork,
  cardName,
  price,
  PriceRange,
  type CollectionCard,
  type Range,
} from "./EpackCollection";
import { ComcWatchEditor, type ComcProduct } from "./ComcAdditions";
import { CatalogueCapture } from "./CatalogueCapture";
type Offer = {
  id: string;
  title: string;
  amount: number;
  currency: string;
  url: string;
  included: boolean;
  reviewed: boolean;
  match_status: string;
  match_reason: string;
  bid_count?: number;
  ends_at?: string;
  price_basis?: string;
};
type Scan = {
  offers: Offer[];
  observed_at: string;
  query: string;
  total: number;
};
type Sale = {
  id: number;
  amount: number;
  currency: string;
  sold_on: string;
  condition: string;
  reference: string;
};
type Research = {
  query: string;
  fixed: Scan | null;
  auction: Scan | null;
  sold: Sale[];
  fixed_range: Range[];
  auction_range: Range[];
  sold_range: Range[];
  sold_search_url: string;
  sold_status: "saved_evidence" | "no_saved_evidence";
  comc_link: { product_id: string; condition: string } | null;
};
export function CardResearch({
  card,
  account,
  revision,
  onClose,
  onChanged,
  onRefresh,
  scanBusy,
  externalError = "",
}: {
  card: CollectionCard;
  account: string;
  revision: number;
  onClose: () => void;
  onChanged: () => void;
  onRefresh: () => Promise<void>;
  scanBusy: boolean;
  externalError?: string;
}) {
  const [data, setData] = useState<Research>(),
    [query, setQuery] = useState(""),
    [error, setError] = useState(""),
    [busy, setBusy] = useState(false);
  const [amount, setAmount] = useState(""),
    [currency, setCurrency] = useState("USD"),
    [date, setDate] = useState(new Date().toISOString().slice(0, 10)),
    [condition, setCondition] = useState("Raw"),
    [reference, setReference] = useState("");
  const [confirmed, setConfirmed] = useState(false);
  const [capture, setCapture] = useState<{
    format: string;
    item: string;
    title: string;
  }>();
  useEffect(() => {
    setConfirmed(false);
  }, [account, card.template_id]);
  const [products, setProducts] = useState<ComcProduct[]>([]),
    [link, setLink] = useState("");
  useEffect(() => {
    let active = true;
    void invoke<Research>("research_detail", {
      account,
      template: card.template_id,
    })
      .then((r) => {
        if (active) {
          setData(r);
          setQuery(r.query);
          setLink(
            r.comc_link
              ? `${r.comc_link.product_id}:${r.comc_link.condition}`
              : "",
          );
        }
      })
      .catch((e) => {
        if (active) setError(String(e));
      });
    return () => {
      active = false;
    };
  }, [account, card.template_id, revision]);
  useEffect(() => {
    void invoke<{ products: ComcProduct[] }>("comc_snapshot")
      .then((r) => setProducts(r.products))
      .catch(() => {});
  }, [revision]);
  const action = async (command: string, args: Record<string, unknown>) => {
    setError("");
    setBusy(true);
    try {
      await invoke(command, args);
      if (command === "research_sold_import") {
        setConfirmed(false);
        setAmount("");
        setReference("");
      }
      onChanged();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };
  const linked = products.find(
    (p) => `${p.product_id}:${p.condition}` === link,
  );
  if (capture)
    return (
      <CatalogueCapture
        account={account}
        template={card.template_id}
        {...capture}
        onClose={() => setCapture(undefined)}
      />
    );
  return (
    <DetailDialog title={cardName(card)} onClose={onClose}>
      <div className="compact-toolbar">
        <h2>{cardName(card)}</h2>
        <button onClick={onClose}>Close</button>
      </div>
      <small>
        {card.display_details} · {card.owned} owned
      </small>
      {(error || externalError) && (
        <p role="alert" className="error">
          {error || externalError}
        </p>
      )}
      <div className="research-heading">
        {account !== "holdings" && (
          <Artwork card={card} account={account} detailed />
        )}
        <div>
          <label>
            eBay search phrase
            <input
              maxLength={256}
              value={query}
              onChange={(e) => setQuery(e.target.value)}
            />
          </label>
          <div className="compact-toolbar">
            <button
              disabled={busy}
              onClick={() =>
                void action("research_query", {
                  account,
                  template: card.template_id,
                  phrase: query,
                })
              }
            >
              Save search
            </button>
            <button
              disabled={busy}
              onClick={() =>
                void action("research_query", {
                  account,
                  template: card.template_id,
                  phrase: "",
                })
              }
            >
              Reset search
            </button>
            <button
              disabled={scanBusy || busy}
              onClick={() => void onRefresh()}
            >
              Refresh this card
            </button>
          </div>
          <small>
            Save corrections before refreshing. Saved results may use an earlier
            phrase.
          </small>
          <p>
            Buy It Now <PriceRange values={data?.fixed_range || []} />
          </p>
          <p>
            Auction bid/start <PriceRange values={data?.auction_range || []} />
          </p>
          <p>
            Sold · 90 days <PriceRange values={data?.sold_range || []} />
          </p>
        </div>
      </div>
      {(["fixed", "auction"] as const).map((format) => {
        const scan = data?.[format];
        return (
          <details key={format} open={format === "fixed"}>
            <summary>
              {format === "fixed"
                ? "Buy It Now candidates"
                : "Auction candidates"}{" "}
              · {scan?.offers.length || 0}
            </summary>
            {scan && (
              <small>
                {scan.observed_at} UTC · sample of {scan.offers.length}/
                {scan.total} · Search: {scan.query}
              </small>
            )}
            <div className="table-scroll">
              <table className="dense-table">
                <thead>
                  <tr>
                    <th>Use</th>
                    <th>Listing</th>
                    <th>Item price</th>
                    <th>Match / auction details</th>
                  </tr>
                </thead>
                <tbody>
                  {scan?.offers.map((offer) => (
                    <tr key={offer.id}>
                      <td>
                        <input
                          type="checkbox"
                          aria-label={`Include ${offer.title}`}
                          checked={offer.included}
                          disabled={busy}
                          onChange={(e) =>
                            void action("research_review", {
                              account,
                              template: card.template_id,
                              format,
                              item: offer.id,
                              included: e.target.checked,
                            })
                          }
                        />
                      </td>
                      <td>
                        <a
                          href={offer.url}
                          onClick={(e) => {
                            e.preventDefault();
                            void invoke("research_open_url", {
                              url: offer.url,
                            }).catch((e) => setError(String(e)));
                          }}
                          target="_blank"
                          rel="noreferrer"
                        >
                          {offer.title}
                        </a>
                      </td>
                      <td>
                        {price(offer.amount, offer.currency)}
                        <small>Shipping/tax excluded</small>
                      </td>
                      <td>
                        {offer.reviewed ? "Your review" : offer.match_status}
                        <small>{offer.match_reason}</small>
                        <button
                          disabled={busy}
                          onClick={() =>
                            setCapture({
                              format,
                              item: offer.id,
                              title: offer.title,
                            })
                          }
                        >
                          Save to catalogue
                        </button>
                        {format === "auction" && (
                          <small>
                            {offer.price_basis} · {offer.bid_count ?? "Unknown"}{" "}
                            bids · Ends {offer.ends_at || "unknown"}
                          </small>
                        )}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
            {!scan && <p>No saved scan.</p>}
          </details>
        );
      })}
      <details open>
        <summary>
          Completed sales · last 90 days · {data?.sold.length || 0} saved
          comparables
        </summary>
        <div className="compact-toolbar">
          <button
            disabled={!data?.sold_search_url}
            onClick={() => {
              if (data)
                void invoke("research_open_url", {
                  url: data.sold_search_url,
                }).catch((e) => setError(String(e)));
            }}
          >
            Find completed sales
          </button>
        </div>
        <p>
          Automatic sold-price retrieval is unavailable. Use completed-sales
          research and confirmed manual evidence.
        </p>
        {data?.sold_status === "no_saved_evidence" && (
          <p>
            No saved sale evidence from the last 90 days. This does not mean no
            cards sold.
          </p>
        )}
        <p>
          Match the exact year, set, card number, parallel and condition. Use
          the actual item sale price, excluding shipping and tax. A hidden
          accepted Best Offer price is unknown; eBay Product Research can show
          the accepted amount.
        </p>
        <PriceRange values={data?.sold_range || []} />
        <label>
          <input
            type="checkbox"
            checked={confirmed}
            onChange={(e) => setConfirmed(e.target.checked)}
          />
          I verified the exact card/parallel and condition, and the actual
          transaction price for every sale I am recording or importing.
        </label>
        <form
          onSubmit={(e) => {
            e.preventDefault();
            if (!confirmed) return;
            void action("research_sold_import", {
              account,
              template: card.template_id,
              sales: [
                { amount, currency, sold_on: date, condition, reference },
              ],
              confirmed,
            });
          }}
        >
          <div className="compact-form">
            <label>
              Sold price
              <input
                required
                inputMode="decimal"
                value={amount}
                onChange={(e) => setAmount(e.target.value)}
              />
            </label>
            <label>
              Currency
              <select
                value={currency}
                onChange={(e) => setCurrency(e.target.value)}
              >
                <option>USD</option>
                <option>CAD</option>
              </select>
            </label>
            <label>
              Sale date
              <input
                type="date"
                required
                value={date}
                onChange={(e) => setDate(e.target.value)}
              />
            </label>
            <label>
              Condition
              <input
                required
                maxLength={128}
                value={condition}
                onChange={(e) => setCondition(e.target.value)}
              />
            </label>
          </div>
          <label>
            eBay reference URL
            <input
              required
              type="url"
              maxLength={2048}
              value={reference}
              onChange={(e) => setReference(e.target.value)}
            />
          </label>
          <button disabled={busy || !confirmed}>Record confirmed sale</button>
        </form>
        <label>
          Import sales JSON
          <input
            type="file"
            accept=".json,application/json"
            disabled={busy || !confirmed}
            onChange={(e) => {
              const file = e.target.files?.[0];
              if (!file) return;
              if (file.size > 1024 * 1024) {
                setError("Sales file exceeds 1 MB.");
                return;
              }
              void file
                .text()
                .then((t) =>
                  action("research_sold_import", {
                    account,
                    template: card.template_id,
                    sales: JSON.parse(t),
                    confirmed,
                  }),
                )
                .catch((e) => setError(String(e)));
            }}
          />
        </label>
        <small>
          JSON array fields: amount (decimal string), currency, sold_on
          (YYYY-MM-DD), condition, reference. Record comparable confirmed eBay
          sales.
        </small>
        <table className="dense-table">
          <thead>
            <tr>
              <th>Sold price</th>
              <th>Date</th>
              <th>Condition</th>
              <th>Source · manually confirmed</th>
            </tr>
          </thead>
          <tbody>
            {data?.sold.map((s) => (
              <tr key={s.id}>
                <td>{price(s.amount, s.currency)}</td>
                <td>{s.sold_on}</td>
                <td>{s.condition}</td>
                <td>
                  <a
                    href={s.reference}
                    onClick={(e) => {
                      e.preventDefault();
                      void invoke("research_open_url", {
                        url: s.reference,
                      }).catch((e) => setError(String(e)));
                    }}
                    target="_blank"
                    rel="noreferrer"
                  >
                    eBay evidence
                  </a>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </details>
      <details>
        <summary>COMC link and watch limit</summary>
        <p>
          Choose the exact product and condition; this link is confirmed by you.
        </p>
        <select
          aria-label="COMC product and condition"
          value={link}
          onChange={(e) => setLink(e.target.value)}
        >
          <option value="">Choose observed COMC product…</option>
          {products.map((p) => (
            <option
              key={`${p.product_id}:${p.condition}`}
              value={`${p.product_id}:${p.condition}`}
            >
              {p.title} · condition {p.condition}
            </option>
          ))}
        </select>
        <button
          disabled={!linked || busy}
          onClick={() =>
            linked &&
            void action("comc_link", {
              account,
              template: card.template_id,
              product: linked.product_id,
              condition: linked.condition,
            })
          }
        >
          Confirm product link
        </button>
        {linked &&
          data?.comc_link?.product_id === linked.product_id &&
          data.comc_link.condition === linked.condition && (
            <ComcWatchEditor product={linked} onChanged={onChanged} />
          )}
      </details>
    </DetailDialog>
  );
}
