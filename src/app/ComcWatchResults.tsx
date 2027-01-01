import { useEffect, useMemo, useState } from "react";
import { CopyReport } from "./ComcRunReport";
import { comcDollars, observedTime, searchError } from "./comcSearch";
import { scoreLabels, tiers, type WatchlistClient, type WatchResults, type WatchRow } from "./watchlistClient";

const dollars = (value: number | null) => value == null ? "—" : comcDollars.format(value / 100);
const roi = (bps: number | null) => bps == null ? "—" : (bps / 100).toFixed(2) + "%";
const players = (row: WatchRow) => row.matches.map(m => m.player + " · " + tiers[m.tier]).join(" / ");
const pageSize = 30;

function Results({ results, onViewSales }: {
  results: WatchResults; onViewSales: (url: string) => void;
}) {
  const [player, setPlayer] = useState("");
  const [tier, setTier] = useState("");
  const [profit, setProfit] = useState("");
  const [turnover, setTurnover] = useState("");
  const [candidates, setCandidates] = useState(false);
  const [sort, setSort] = useState("profit");
  const [top, setTop] = useState("10");
  const [offset, setOffset] = useState(0);
  const { rows, summary } = results;
  const names = useMemo(() => [...new Set(rows.flatMap(row => row.matches.map(m => m.player)))].sort(), [rows]);
  const shown = useMemo(() => rows.filter(row =>
    (!candidates || row.score.status === "candidate") &&
    (!profit || (row.score.profitCents != null && row.score.profitCents >= Math.round(Number(profit) * 100))) &&
    (!turnover || row.score.salesPer30Days >= Number(turnover)) &&
    row.matches.some(m => (!player || m.player === player) && (!tier || m.tier === tier)),
  ).sort((a, b) => {
    switch (sort) {
      case "player": return players(a).localeCompare(players(b));
      case "tier": return a.matches[0].tier.localeCompare(b.matches[0].tier);
      case "turnover": return b.score.salesPer30Days - a.score.salesPer30Days;
      default: return (b.score.profitCents ?? -Infinity) - (a.score.profitCents ?? -Infinity);
    }
  }), [rows, player, tier, sort, profit, turnover, candidates]);
  const valid = Number.isInteger(Number(top)) && Number(top) >= 1 && Number(top) <= 100;
  const report = shown.slice(0, valid ? Number(top) : 0).map(row => [
    players(row), row.card.title, "USD ask " + dollars(row.card.askingCents),
    row.listingsAt ? row.priceLevels.map(level => level.copies + " × " + dollars(level.cents)).join(", ") : "Listings unverified",
    row.score.comps + " comps", "median " + dollars(row.score.medianCents),
    "credit profit " + dollars(row.score.profitCents), "ROI " + roi(row.score.roiBps),
    scoreLabels[row.score.status], row.card.sourceUrl,
  ].join(" | ")).join("\n");
  const excluded = Object.entries(summary.rejected);
  return <>
    {summary.startedAt && <div className="hockey-run-report">
      <strong>{rows.filter(r => r.score.status === "candidate").length} strong candidates · {summary.eligible} eligible · {summary.verifiedAsks} with verified listings
        {" · "}{excluded.reduce((total, [, count]) => total + count, 0)} rejected</strong>
      <small>Started {observedTime(summary.startedAt).toLocaleString()} · {summary.queried} cards queried
        {" · "}{summary.checked} sales checks · {summary.reused} reused · {summary.skipped} skipped</small>
      {!!excluded.length && <details>
        <summary>Exclusions</summary>
        {excluded.map(([reason, count]) => <small key={reason}>{reason} · {count}</small>)}
      </details>}
    </div>}
    {!rows.length ? <p>No eligible listings saved for this mode yet.</p> : <>
      <div className="comc-inventory-filters">
        <label>Player<select value={player} onChange={e => { setPlayer(e.target.value); setOffset(0); }}>
          <option value="">All players</option>
          {names.map(name => <option key={name}>{name}</option>)}
        </select></label>
        <label>Tier<select value={tier} onChange={e => { setTier(e.target.value); setOffset(0); }}>
          <option value="">All tiers</option>
          {Object.entries(tiers).map(([value, name]) => <option key={value} value={value}>{name}</option>)}
        </select></label>
        <label>Sort by<select value={sort} onChange={e => { setSort(e.target.value); setOffset(0); }}>
          <option value="profit">Highest profit</option>
          <option value="turnover">Fastest turnover</option>
          <option value="player">Player</option><option value="tier">Tier</option>
        </select></label>
        <label>Top rows (1–100)<input type="number" min={1} max={100} value={top} onChange={e => setTop(e.target.value)} /></label>
        <CopyReport label="Copy top rows" text={report} disabled={!valid || !shown.length} />
      </div>
      <details>
        <summary>Filter by profit and turnover{(candidates || profit || turnover) && " · Active"}</summary>
        <div className="comc-inventory-filters">
          <label>Minimum profit (USD)<input type="number" step="0.01" value={profit}
            onChange={e => { setProfit(e.target.value); setOffset(0); }} /></label>
          <label>Sales per 30 days, min<input type="number" min={0} step="0.1" value={turnover}
            onChange={e => { setTurnover(e.target.value); setOffset(0); }} /></label>
          <label className="hockey-checkbox"><input type="checkbox" checked={candidates}
            onChange={e => { setCandidates(e.target.checked); setOffset(0); }} /> Strong candidates only</label>
        </div>
      </details>
      <div className="comc-inventory-summary">
        <small>{shown.length ? `${offset + 1}–${Math.min(offset + pageSize, shown.length)} of ${shown.length}` : "No matching results"}
          {" · "}USD · Net profit is estimated store credit. A dash means unavailable.</small>
        {shown.length > pageSize && <div className="hockey-inline-actions">
          <button type="button" disabled={!offset} onClick={() => setOffset(offset - pageSize)}>Previous</button>
          <button type="button" disabled={offset + pageSize >= shown.length} onClick={() => setOffset(offset + pageSize)}>Next</button>
        </div>}
      </div>
      {!!shown.length && <div className="comc-inventory-table hockey-scan-results" tabIndex={0} aria-label="Eligible listings">
        <table>
          <thead><tr>
            <th scope="col">Player · Tier / Variant</th><th scope="col">Ask / Cost</th>
            <th scope="col">Comps / Median</th><th scope="col">Latest sale</th>
            <th scope="col">Net profit / ROI</th><th scope="col">Status</th>
          </tr></thead>
          <tbody>
            {shown.slice(offset, offset + pageSize).map(row => {
              const { card, score, priceLevels, listingsAt } = row;
              const seen = observedTime(row.observedAt);
              const indexed = summary.startedAt && seen < observedTime(summary.startedAt);
              return <tr key={card.sourceUrl}>
                <th scope="row">
                  <strong>{players(row)}</strong>
                  <a href={card.sourceUrl} target="_blank" rel="noreferrer">{card.title}</a>
                  <small>{indexed ? "Indexed ask" : "Ask observed"} · {seen.toLocaleString()}</small>
                </th>
                <td data-label="Ask / Cost">
                  {dollars(card.askingCents)} / {dollars(score.buyerCostCents)}
                  <small>Change {dollars(score.priceChangeCents)}</small>
                  {listingsAt ? <>
                    <small>{priceLevels[0].copies} at lowest ask</small>
                    <small>{priceLevels[1] ? `Next ${dollars(priceLevels[1].cents)} × ${priceLevels[1].copies}` : "No higher ask shown"}</small>
                    <details>
                      <summary>{card.copiesForSale} visible · all prices</summary>
                      <small>Checked {observedTime(listingsAt).toLocaleString()}</small>
                      {priceLevels.map(level => <small key={level.cents}>{dollars(level.cents)} × {level.copies}</small>)}
                    </details>
                  </> : <small>Live listings unverified</small>}
                </td>
                <td data-label="Comps / Median">
                  {score.comps} / {dollars(score.medianCents)}
                  <small>{score.salesPer30Days.toFixed(1)} per 30 days</small>
                </td>
                <td data-label="Latest sale">
                  {dollars(score.latestCents)}
                  {score.latestMaxCents !== score.latestCents && "–" + dollars(score.latestMaxCents)}
                  {score.latestDate && <small>{score.latestDate} · {score.daysSinceSale}d ago</small>}
                </td>
                <td data-label="Net profit / ROI">{dollars(score.profitCents)} / {roi(score.roiBps)}</td>
                <td data-label="Status">
                  <strong className={score.status === "candidate" ? "connection-connected" : undefined}>{scoreLabels[score.status]}</strong>
                  <small>{score.confidence} confidence · {score.fresh ? "fresh" : "stale"}</small>
                  <button type="button" onClick={() => onViewSales(card.sourceUrl)}>View sales</button>
                </td>
              </tr>;
            })}
          </tbody>
        </table>
      </div>}
    </>}
  </>;
}

export function ComcWatchResults({ client, revision, discovery, onDiscovery, onViewSales }: {
  client: WatchlistClient; revision: number; discovery: boolean; onDiscovery: (discovery: boolean) => void;
  onViewSales: (url: string) => void;
}) {
  const [results, setResults] = useState<WatchResults>();
  const [reload, setReload] = useState(0);
  const [error, setError] = useState("");
  useEffect(() => {
    let active = true;
    setResults(undefined);
    setError("");
    void client.results(discovery).then(
      data => { if (active) setResults(data); },
      cause => { if (active) setError(searchError(cause, "Could not load watchlist results.")); });
    return () => { active = false; };
  }, [client, discovery, reload, revision]);
  return <section className="panel watch-results">
    <div className="hockey-inline-actions">
      <button type="button" aria-pressed={!discovery} onClick={() => onDiscovery(false)}>Watchlist results</button>
      <button type="button" aria-pressed={discovery} onClick={() => onDiscovery(true)}>Discovery suggestions</button>
      <button type="button" onClick={() => setReload(v => v + 1)}>Refresh results</button>
    </div>
    <small>Counts cover visible Buy Now copies on the first card page. Refresh results reloads saved data. Run a scan to check expired prices.</small>
    {error ? <p role="alert">{error}</p> : results ? <Results results={results} onViewSales={onViewSales} /> : <p>Loading listings…</p>}
  </section>;
}
