import { useEffect, useState } from "react";

type Seed = { sourceUrl: string; title: string; cachedRows: number };
type Input = { day: string; minimumCents: number; maximumCents: number; selectedUrls: string[] };
type Target = { salesCount: number; lastSale: string; resaleAskCents: number; rawMedianCents: number };
type Copy = {
  itemId: string;
  listedAt: string | null;
  costCents: number;
  profitCents: number;
  maxBuyCents: number;
  competitors: number;
};
type Decision = {
  title: string;
  sourceUrl: string;
  displayedCents: number | null;
  reason: string | null;
  target: Target | null;
  copy: Copy | null;
};
type Report = {
  pages: number;
  scanned: number;
  selected: number;
  reviewed: number;
  passed: Decision[];
  examples: Decision[];
  rejections: Record<string, number>;
  seedRejections: Record<string, number>;
  watchlist: Array<{ title: string; salesCount: number; lastSale: string; pricingIssue: string | null }>;
  paper: Array<{
    sample: { day: string; title: string; itemId: string; resaleAskCents: number };
    review: { weekOne: string; weekTwo: string };
  }>;
  interruption: string | null;
};

export type QuickFlipTransport = {
  catalogue: (day: string) => Promise<Seed[]>;
  run: (input: Input) => Promise<Report>;
};

const usd = new Intl.NumberFormat("en-US", { style: "currency", currency: "USD" });
const price = (value: number) => usd.format(value / 100);
const comcDate = () => new Intl.DateTimeFormat("sv-SE", { timeZone: "America/Los_Angeles" }).format();
const errorText = (cause: unknown) => typeof cause === "string" ? cause
  : cause instanceof Error ? cause.message : "The Quick Flip trial could not finish.";

export function ComcQuickFlip({ transport }: { transport: QuickFlipTransport }) {
  const [catalogue, setCatalogue] = useState<Seed[]>([]);
  const [selected, setSelected] = useState<string[]>([]);
  const [manual, setManual] = useState("");
  const [minimum, setMinimum] = useState("3.00");
  const [maximum, setMaximum] = useState("10.00");
  const [running, setRunning] = useState(false);
  const [error, setError] = useState("");
  const [catalogueError, setCatalogueError] = useState("");
  const [report, setReport] = useState<Report>();
  useEffect(() => {
    let active = true;
    void transport.catalogue(comcDate()).then(
      value => { if (active) setCatalogue(value); },
      cause => { if (active) setCatalogueError(errorText(cause)); },
    );
    return () => { active = false; };
  }, [transport]);

  async function run() {
    setRunning(true);
    setError("");
    setReport(undefined);
    try {
      const selectedUrls = [...new Set([...selected, ...manual.split(/\r?\n/).map(url => url.trim()).filter(Boolean)])];
      setReport(await transport.run({
        day: comcDate(),
        minimumCents: Math.round(Number(minimum) * 100),
        maximumCents: Math.round(Number(maximum) * 100),
        selectedUrls,
      }));
    } catch (cause) {
      setError(errorText(cause));
    } finally {
      setRunning(false);
    }
  }

  return <section aria-label="Quick Flip trial">
    <h2>Quick Flip Trial</h2>
    <p>Experimental read-only scan of up to five Recently Added pages for raw base Upper Deck Young Guns.</p>
    <form onSubmit={event => { event.preventDefault(); void run(); }}>
      <fieldset disabled={running}>
        <legend>Acquisition range in USD</legend>
        <label>Minimum <input type="number" min="3" max="10" step="0.01" required value={minimum}
          onChange={event => setMinimum(event.target.value)} /></label>{" "}
        <label>Maximum <input type="number" min="3" max="10" step="0.01" required value={maximum}
          onChange={event => setMaximum(event.target.value)} /></label>
        <details>
          <summary>Choose up to 25 seed cards</summary>
          <p>Leave the selection blank to start with the most active cards in saved sales history.</p>
          {catalogueError && <p role="alert">{catalogueError}</p>}
          <label>Saved catalogue
            <select multiple size={Math.max(2, Math.min(8, catalogue.length))} value={selected}
              onChange={event => setSelected([...event.target.selectedOptions].map(option => option.value))}>
              {catalogue.map(card => <option key={card.sourceUrl} value={card.sourceUrl}>
                {card.title} · {card.cachedRows} cached sales in 30 days
              </option>)}
            </select>
          </label>
          <label>Other COMC catalogue card URLs, one per line
            <textarea value={manual} onChange={event => setManual(event.target.value)} rows={3} />
          </label>
        </details>
        <button type="submit">Run Quick Flip Trial</button>
      </fieldset>
    </form>

    {running && <p role="status">Reading COMC. Complete security verification in the COMC window if prompted.</p>}
    {error && <p role="alert">{error}</p>}
    {report && <>
      <p role="status">{report.pages} of 5 pages · {report.scanned} distinct catalogue listings scanned · {report.passed.length} passed.
        {" "}{report.reviewed} of {report.selected} seed cards checked.</p>
      {report.interruption && <p role="alert">{report.interruption}</p>}
      {report.selected === 0 && <p>Choose catalogue cards to try when the saved sales cache has too few recent sales.</p>}
      {report.passed.length > 0 && <div className="comc-table-wrap">
        <table>
          <caption>Qualifying copies, newest listings first</caption>
          <thead><tr>
            <th>Card and item</th><th>Listed</th><th>Buy cost</th><th>Resale ask</th><th>Estimated credit profit</th>
            <th>Maximum buy</th><th>Sales / last sale</th><th>Competing copies</th>
          </tr></thead>
          <tbody>{report.passed.map(({ title, sourceUrl, copy, target }) => copy && target && <tr key={copy.itemId}>
            <td><a href={sourceUrl} target="_blank" rel="noreferrer">{title}</a> · {copy.itemId}</td>
            <td>{copy.listedAt ? new Date(copy.listedAt).toLocaleString() : "Unknown"}</td>
            <td>{price(copy.costCents)}</td>
            <td>{price(target.resaleAskCents)} {target.rawMedianCents !== target.resaleAskCents &&
              <small>({price(target.rawMedianCents)} displayed median)</small>}</td>
            <td>{price(copy.profitCents)}</td><td>{price(copy.maxBuyCents)}</td>
            <td>{target.salesCount} / {target.lastSale}</td><td>{copy.competitors}</td>
          </tr>)}</tbody>
        </table>
        <p>Estimates use the 5% fixed-price fee and COMC credit before cash-out.</p>
      </div>}
      <details open>
        <summary>Rejection summary</summary>
        <Rejections counts={report.rejections} />
        {Object.keys(report.seedRejections).length > 0 && <>
          <h3>Seed card checks</h3><Rejections counts={report.seedRejections} />
        </>}
        {report.examples.length > 0 && <ul>
          {report.examples.map(item => <li key={item.sourceUrl}>
            {item.title}{item.displayedCents === null ? "" : ` · ${price(item.displayedCents)} displayed`} · {item.reason}
          </li>)}
        </ul>}
      </details>
      {report.watchlist.length > 0 && <details>
        <summary>{report.watchlist.length} cards met the sales activity rule</summary>
        <ol>{report.watchlist.map(card => <li key={card.title}>
          {card.title} · {card.salesCount} sales · last {card.lastSale}
          {card.pricingIssue && ` · ${card.pricingIssue}`}
        </li>)}</ol>
      </details>}
      <details>
        <summary>Paper sample ({report.paper.length}/10)</summary>
        <p>Rerun after 7 or 14 days to check for exact-card sales at or above the target. A sale is evidence of demand only.</p>
        {report.paper.length > 0 && <ul>{report.paper.map(({ sample, review }) => <li key={sample.itemId}>
          {sample.title} · {sample.day} · {price(sample.resaleAskCents)} target · Day 7 {review.weekOne} · Day 14 {review.weekTwo}
        </li>)}</ul>}
      </details>
    </>}
  </section>;
}

function Rejections({ counts }: { counts: Record<string, number> }) {
  const reasons = Object.entries(counts).sort((left, right) => right[1] - left[1]);
  return reasons.length > 0 && <ul>{reasons.map(([reason, count]) => <li key={reason}>{count} · {reason}</li>)}</ul>;
}
