import type { HockeyTransport } from "./hockeyTransport";
import { useEffect, useState } from "react";
import { ListingPriceComparison, PriceHistoryGraph, RecentSalePrices } from "./ScanCardPriceHistory";
import {
  comcDollars as dollars, describeCriteria, hockeyYears, newSearchCriteria, searchError, setLabel, useIndexedSets,
  type BrowseCardPage, type BrowseSet, type SalesActivity, type SearchResultTarget,
} from "./comcSearch";


function observedTime(value: string) {
  return new Date(value.replace(" ", "T") + (/Z$|[+-]\d{2}:\d{2}$/.test(value) ? "" : "Z"));
}

function observedDate(value: string) {
  if (/^\d{4}-\d{2}-\d{2}$/.test(value)) return value;
  const time = observedTime(value);
  return Number.isNaN(time.getTime()) ? value : time.toLocaleDateString();
}

function recheckDate(value: string) {
  return `Market recheck ${observedTime(value).getTime() <= Date.now() ? "due since " : ""}${observedDate(value)}`;
}

const activityReasonLabels: Record<NonNullable<SalesActivity["deferralReason"]>, string> = {
  inactive: "Inactive",
  noRecordedSales: "No recorded sales",
  lowVolume: "Low sales volume",
};

function CardSalesActivity({ activity, priceSaleOn }: { activity?: SalesActivity | null; priceSaleOn?: string }) {
  if (!activity) return <small className="hockey-sales-activity">Sales activity unknown</small>;
  const { evidence, deferralReason, checkedAt, recheckAt } = activity;
  const windows = [7, 30, ...evidence.counts.map(count => count.days).filter(days => days !== 7 && days !== 30)];
  const counts = windows.map(days => {
    const entry = evidence.counts.find(count => count.days === days);
    return `${days}d sales ${entry ? (entry.complete ? "" : "≥") + entry.count.toLocaleString() : "unknown"}`;
  });
  const latest = evidence.noRecordedSales ? "No recorded sales" : evidence.latestSaleOn
    ? `Latest sale ${evidence.latestSaleOn}` : "Latest sale unknown";

  return <div className="hockey-sales-activity">
    {deferralReason && <strong>{activityReasonLabels[deferralReason]}</strong>}
    {!(deferralReason === "noRecordedSales" && evidence.noRecordedSales) &&
      evidence.latestSaleOn !== priceSaleOn && <small>{latest}</small>}
    <small>{counts.join(" · ")}</small>
    <small>Counts as of {observedDate(evidence.asOf)} · Checked {observedDate(checkedAt)}</small>
    {deferralReason && recheckAt && <small>{recheckDate(recheckAt)}</small>}
  </div>;
}

type ResultQuery =
  | { year: number; set: string }
  | SearchResultTarget;

function CardResults({ transport, query, revision, onViewSales }: {
  transport: HockeyTransport;
  query: ResultQuery;
  revision: number;
  onViewSales: (url: string) => void;
}) {
  const [offset, setOffset] = useState(0);
  const [page, setPage] = useState<BrowseCardPage>();
  const [error, setError] = useState("");
  const [reload, setReload] = useState(0);
  const scanResults = !("year" in query);

  useEffect(() => {
    let active = true;
    setPage(undefined);
    setError("");
    const [command, args] = "collection" in query
      ? ["hockey_search_collection_results", { id: query.collection.id, offset }] as const
      : "criteria" in query
        ? ["hockey_search_results", { criteria: query.criteria, offset }] as const
        : ["hockey_browse_cards", { ...query, offset }] as const;
    void transport.command<BrowseCardPage>(command, args).then(
      result => {
        if (!active) return;
        if (offset > 0 && result.total <= offset) setOffset(0);
        else setPage(result);
      },
      cause => { if (active) setError(searchError(cause, "Could not load indexed cards.")); },
    );
    return () => { active = false; };
  }, [transport, query, offset, revision, reload]);

  return <>
    {error && <p role="alert">{error} <button type="button" onClick={() => setReload(value => value + 1)}>Retry</button></p>}
    {!page && !error && <p role="status">Loading indexed cards…</p>}
    {page && <>
      {scanResults && <p className="muted">{page.includesSavedCards
        ? "Includes matching saved cards and scan listings. Saved prices show the date observed."
        : "Showing unmarked raw listings with a verified unmarked raw USD sale in the past 7 days."}</p>}
      <div className="comc-inventory-summary">
        <p role="status">{page.total > 0
          ? `Showing ${(page.offset + 1).toLocaleString()}–${(page.offset + page.rows.length).toLocaleString()} of ${page.total.toLocaleString()} ${page.includesSavedCards ? "matching cards and listings" : scanResults ? "listing results" : "indexed cards"}.`
          : scanResults && !page.includesSavedCards ? "No matching raw listings with a verified raw sale in the past 7 days." : "No matching cards saved for this search yet."}</p>
        <div className="hockey-inline-actions">
          <button type="button" disabled={page.offset === 0} onClick={() => setOffset(Math.max(0, page.offset - page.pageSize))}>Previous</button>
          <button type="button" disabled={page.offset + page.rows.length >= page.total} onClick={() => setOffset(page.offset + page.pageSize)}>Next</button>
        </div>
      </div>
      {page.rows.length > 0 && <div className={`comc-inventory-table${scanResults ? " hockey-scan-results" : ""}`} tabIndex={0} aria-label={scanResults ? "Scan results" : "Indexed cards"}>
        <table>
          <thead>
            <tr>
              <th scope="col">Card</th>
              {scanResults && <th scope="col">Owned</th>}
              <th scope="col">Copies for sale</th>
              <th scope="col">Saved listing price (USD)</th>
              {scanResults && <>
                <th scope="col">Latest 5 sales (USD)</th>
                <th scope="col">Price history</th>
              </>}
              <th scope="col">Sales</th>
            </tr>
          </thead>
          <tbody>
            {page.rows.map(card => <tr key={`${card.catalogId}:${card.listingFormat ?? ""}`}>
              <th scope="row">
                {card.sourceUrl ? <a href={card.sourceUrl} target="_blank" rel="noreferrer">{card.title}</a> : card.title}
              </th>
              {scanResults && <td className="hockey-owned-copies" data-label="Owned">{card.scanDetails?.ownedCopies ?? 0}</td>}
              <td data-label="Copies for sale">{card.copiesForSale ?? "Unknown"}</td>
              <td data-label="Listing price (USD)">
                {card.askingCents != null && <>
                  {card.listingFormat === "auction" ? "Bid " : card.listingFormat === "fixedPrice" ? "Asking " : ""}
                  {dollars.format(card.askingCents / 100)}
                </>}
                {card.askingCents == null && "Unknown"}
                {card.listingFormat === "auction" && card.listingUrl && <><br />
                  <a href={card.listingUrl} target="_blank" rel="noreferrer">Open auction</a>
                </>}
                {scanResults && <ListingPriceComparison listingCents={card.askingCents} latest={card.scanDetails?.salePrices[0]} comparison={card.priceComparison} />}
                {card.observedAt && <small className="hockey-observed-at">
                  {observedDate(card.observedAt)}
                </small>}
              </td>
              {scanResults && <>
                <td data-label="Latest 5 sales (USD)"><RecentSalePrices sales={card.scanDetails?.salePrices ?? []} /></td>
                <td data-label="Price history"><PriceHistoryGraph sales={card.scanDetails?.salePrices ?? []} /></td>
              </>}
              <td data-label="Sales activity">
                <button type="button" onClick={() => onViewSales(card.sourceUrl || card.catalogId)}>View sales</button>
                {card.priceDeferral && <div className="hockey-price-deferral">
                  <strong>{card.priceDeferral.reason === "belowMinimum" ? "Below $1" : "Above $250"} · {dollars.format(card.priceDeferral.priceCents / 100)}</strong>
                  <small>Latest sale {card.priceDeferral.soldOn}</small>
                  <small>First page checked {observedDate(card.priceDeferral.checkedAt)}</small>
                  <small>{recheckDate(card.priceDeferral.recheckAt)}</small>
                </div>}
                <CardSalesActivity activity={card.salesActivity} priceSaleOn={card.priceDeferral?.soldOn} />
              </td>
            </tr>)}
          </tbody>
        </table>
      </div>}
    </>}
  </>;
}

export function HockeyBrowse({ transport, visible, revision, requestedResults, onScan, onViewSales }: {
  transport: HockeyTransport;
  visible: boolean;
  revision: number;
  requestedResults?: SearchResultTarget;
  onScan: (target: SearchResultTarget) => void;
  onViewSales: (url: string) => void;
}) {
  const [year, setYear] = useState(hockeyYears[0]);
  const [selectedSet, setSelectedSet] = useState<BrowseSet>();
  const [setFilter, setSetFilter] = useState("");
  const [resultQuery, setResultQuery] = useState<ResultQuery>();
  const [setRevision, setSetRevision] = useState(0);
  const searchResults = !!resultQuery && !("year" in resultQuery);
  const { sets, error } = useIndexedSets(transport, year, visible && !searchResults, revision + setRevision);

  useEffect(() => {
    if (requestedResults) setResultQuery(requestedResults);
  }, [requestedResults]);

  function selectYear(value: number) {
    setYear(value);
    setSelectedSet(undefined);
    setSetFilter("");
    setResultQuery(undefined);
  }

  function selectSet(value: BrowseSet) {
    setSelectedSet(value);
    setResultQuery({ year, set: value.path });
  }

  const filtered = sets?.filter(set => set.name.toLocaleLowerCase().includes(setFilter.trim().toLocaleLowerCase()));

  return <div className="hockey-browse">
    {resultQuery && !("year" in resultQuery) ? <section className="panel" aria-label="Search results">
      <div className="comc-inventory-actions">
        <button type="button" onClick={() => selectYear("criteria" in resultQuery ? resultQuery.criteria.year ?? year : year)}>Browse by year</button>
        <button type="button" onClick={() => onScan(resultQuery)}>Scan again</button>
      </div>
      <h2>{"collection" in resultQuery ? `${resultQuery.collection.name} results` : "Search results"}</h2>
      {"criteria" in resultQuery && <p>{describeCriteria(resultQuery.criteria)}</p>}
      {visible && <CardResults key={JSON.stringify(resultQuery)} transport={transport} query={resultQuery}
        revision={revision} onViewSales={onViewSales} />}
    </section> : <>
      <section className="panel" aria-label="Browse indexed hockey cards">
        <h2>Browse years</h2>
        <div className="hockey-year-buttons">
          {hockeyYears.map(value => <button key={value} type="button" aria-pressed={value === year}
            onClick={() => selectYear(value)}>{value}</button>)}
        </div>
        <div className="comc-inventory-summary">
          <h3>{year} products</h3>
          <button type="button" onClick={() => onScan({ criteria: newSearchCriteria(year) })}>Scan this year</button>
        </div>
        {error && <p role="alert">{error} <button type="button" onClick={() => setSetRevision(value => value + 1)}>Retry</button></p>}
        {!sets && !error && <p role="status">Loading indexed products…</p>}
        {sets?.length === 0 && <p>No products are indexed for {year} yet.</p>}
        {sets && sets.length > 0 && <>
          <label>Filter indexed products
            <input value={setFilter} onChange={event => setSetFilter(event.target.value)} />
          </label>
          {filtered?.length === 0 && <p>No products match the filter.</p>}
          <ul className="hockey-set-list">
            {filtered?.map(set => <li key={set.path}>
              <button type="button" aria-pressed={set.path === selectedSet?.path} onClick={() => selectSet(set)}>
                <span>{set.name}</span><small>{set.count.toLocaleString()} cards</small>
              </button>
            </li>)}
          </ul>
        </>}
      </section>
      {selectedSet && resultQuery && "year" in resultQuery && <section className="panel" aria-label="Cards in product">
        <div className="comc-inventory-summary">
          <h2>{selectedSet.name || setLabel(selectedSet.path)}</h2>
          <button type="button" onClick={() => onScan({ criteria: newSearchCriteria(year, selectedSet.path) })}>Scan this product</button>
        </div>
        {visible && <CardResults key={`${year}:${selectedSet.path}`} transport={transport} query={resultQuery}
          revision={revision} onViewSales={onViewSales} />}
      </section>}
    </>}
  </div>;
}
