import { comcDollars, type SavedSalePrice } from "./comcSearch";

export function ListingPriceComparison({ listingCents, latest }: {
  listingCents: number | null;
  latest?: SavedSalePrice;
}) {
  if (listingCents === null || !latest) return <small className="muted hockey-price-comparison-empty">No price comparison</small>;

  const difference = latest.priceCents - listingCents;
  const discount = latest.priceCents > 0 ? difference / latest.priceCents : 0;
  const amount = comcDollars.format(Math.abs(difference) / 100);
  const direction = difference > 0 ? "lower" : "higher";
  let kind = "similar";
  if (latest.priceCents > 0 && difference * 4 > latest.priceCents) {
    kind = "rainbow";
  } else if (Math.abs(difference) > 100) {
    kind = difference > 0 ? "lower" : "higher";
  }
  const label = kind === "rainbow" ? `${(discount * 100).toFixed(1)}% lower` : difference === 0 ? "Equal" : `${amount} ${direction}`;

  return <span className={`hockey-price-comparison hockey-price-comparison--${kind}`}
    title={`Latest recorded sale ${comcDollars.format(latest.priceCents / 100)} on ${latest.soldOn}`}>
    <span className="hockey-price-comparison-icon" aria-hidden="true" />
    <span>{label}</span>
  </span>;
}

export function RecentSalePrices({ sales }: { sales: readonly SavedSalePrice[] }) {
  if (!sales.length) return <small className="muted">No recorded sales</small>;

  return <ol className="hockey-recent-sale-prices">
    {sales.slice(0, 5).map((sale, index) => <li key={`${sale.soldOn}:${index}`}>
      <span>{comcDollars.format(sale.priceCents / 100)}</span>
      <small>{sale.soldOn}</small>
    </li>)}
  </ol>;
}

export function PriceHistoryGraph({ sales }: { sales: readonly SavedSalePrice[] }) {
  if (!sales.length) return <small className="muted">No price history</small>;

  const newest = sales[0];
  const oldest = sales[sales.length - 1];
  let min = newest.priceCents;
  let max = newest.priceCents;
  for (const sale of sales) {
    min = Math.min(min, sale.priceCents);
    max = Math.max(max, sale.priceCents);
  }
  const start = Date.parse(oldest.soldOn);
  const end = Date.parse(newest.soldOn);
  const points = [...sales].reverse().map(sale => {
    const x = end === start ? 110 : 5 + (Date.parse(sale.soldOn) - start) / (end - start) * 210;
    const y = max === min ? 37 : 5 + (max - sale.priceCents) / (max - min) * 64;
    return `${x.toFixed(2)},${y.toFixed(2)}`;
  });
  const low = comcDollars.format(min / 100);
  const high = comcDollars.format(max / 100);
  const range = min === max ? low : `${low} – ${high}`;
  const dates = oldest.soldOn === newest.soldOn ? newest.soldOn : `${oldest.soldOn} – ${newest.soldOn}`;
  const saleCount = `${sales.length.toLocaleString()} ${sales.length === 1 ? "sale" : "sales"}`;

  return <figure className="hockey-price-history">
    <svg viewBox="0 0 220 74" role="img" aria-label={`${saleCount} recorded from ${dates}, price range ${range}`}>
      <path className="hockey-price-history-grid" d="M5 5H215 M5 37H215 M5 69H215" />
      {start === end && min === max
        ? <circle className="hockey-price-history-point" cx="110" cy="37" r="3" />
        : <polyline className="hockey-price-history-line" points={points.join(" ")} />}
    </svg>
    <figcaption>
      <span>{range} · {saleCount}</span>
      <small>{dates}</small>
    </figcaption>
  </figure>;
}
