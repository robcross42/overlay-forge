import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
type Offer = {
  id: string;
  title: string;
  amount: number;
  currency: string;
  url: string;
  shipping?: number | null;
  captured_on?: string;
};
type Research = {
  query: string;
  result: null | {
    observed_at: string;
    query: string;
    source?: string;
    total: number;
    sample_limit: number;
    offers: Offer[];
  };
};
export function MarketResearch({
  account,
  template,
  expanded = false,
  revision = 0,
}: {
  account: string;
  template: string;
  expanded?: boolean;
  revision?: number;
}) {
  const [data, setData] = useState<Research>();
  const [error, setError] = useState("");
  const detailsRef = useRef<HTMLDetailsElement>(null);
  const [open, setOpen] = useState(false);
  useEffect(() => {
    if (detailsRef.current) detailsRef.current.open = expanded;
  }, [expanded]);
  useEffect(() => {
    if (!open) return;
    setError("");
    let active = true;
    void invoke<Research>("market_result", { account, template })
      .then((value) => {
        if (active) setData(value);
      })
      .catch((e) => {
        if (active) setError(String(e));
      });
    return () => {
      active = false;
    };
  }, [revision, account, template, open]);
  return (
    <details
      ref={detailsRef}
      onToggle={(event) => setOpen(event.currentTarget.open)}
    >
      <summary>Buy It Now prices</summary>
      {error && <p role="alert">{error}</p>}
      {data && (
        <>
          <label>
            Marketplace search
            <input
              readOnly
              value={data.query}
              onFocus={(e) => e.target.select()}
            />
          </label>
          <p>No verified sold-price estimate.</p>
          {data.result ? (
            <>
              {data.result.query !== data.query && (
                <p>
                  Card details changed since this scan. Scan again before using
                  these results.
                </p>
              )}
              <small>
                {data.result.source === "ebay_saved_listings"
                  ? "Saved eBay listings · imported"
                  : "eBay asking prices · fetched"}{" "}
                {data.result.observed_at} UTC · sample of up to{" "}
                {data.result.sample_limit} of {data.result.total} results
              </small>
              <p>
                Check variant, grade and quantity. Shipping and tax excluded.
              </p>
              {data.result.offers.length === 0 && (
                <p>No usable listings returned.</p>
              )}
              <ul>
                {data.result.offers.map((o) => (
                  <li key={o.id}>
                    {o.currency} {(o.amount / 100).toFixed(2)} · {o.title}
                    <input
                      aria-label="Listing URL"
                      readOnly
                      value={o.url}
                      onFocus={(e) => e.target.select()}
                    />
                    {o.captured_on && (
                      <small>Captured {o.captured_on} · </small>
                    )}
                    <small>
                      {o.shipping == null
                        ? "Shipping unknown"
                        : `Shipping: ${o.currency} ${(o.shipping / 100).toFixed(2)}`}
                    </small>
                  </li>
                ))}
              </ul>
            </>
          ) : (
            <p>No saved market scan.</p>
          )}
        </>
      )}
    </details>
  );
}
