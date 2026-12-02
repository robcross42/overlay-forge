import { useEffect, useState, type FormEvent } from "react";
import type { MarketPage } from "./ComcMarket";

type Source = "fixture" | "saved";
type Rookie = "rcOnly" | "rcOrRy" | "ryOnly" | "any";
type ResearchQuery = {
  source: Source;
  rookie: Rookie;
  numberedOnly: boolean;
  maxCopies: number | null;
  lookupCap: number;
  season: string;
  player: string;
  set: string;
  condition: string;
  minAsking: string;
  maxAsking: string;
};

type Observation = {
  observedAt: string;
  source: string;
  condition: string | null;
  sales: { soldOn: string; priceCents: number; currency: string }[];
};

type Result =
  | { status: "notFetched" | "lookupFailed" }
  | { status: "noSalesReturned" | "salesReturned"; observation: Observation; cached: boolean };

type Row = {
  card: MarketPage["cards"][number] & {
    research: {
      rc: boolean | null;
      ry: boolean | null;
      numbered: boolean | null;
      printRun: number | null;
      season: string | null;
      player: string | null;
      set: string | null;
    };
  };
  condition: string | null;
  missing: string[];
  result: Result;
};

type Progress = {
  id: string;
  phase: "running" | "cancelling" | "cancelled" | "complete";
  checked: number;
  lookups: number;
  page: { source: Source; capturedAt: string; excluded: number; rows: Row[] };
};

export type ResearchTransport = {
  start: (query: ResearchQuery) => Promise<Progress>;
  poll: (id: string, cancel: boolean) => Promise<Progress>;
};

const initialFilters = {
  rookie: "rcOnly" as Rookie,
  numberedOnly: true,
  maxCopies: "99",
  lookupCap: "1",
  season: "",
  player: "",
  set: "",
  condition: "",
  minAsking: "",
  maxAsking: "",
};

const textFields = [
  ["season", "Season"],
  ["player", "Player"],
  ["set", "Set"],
  ["condition", "Grade or condition"],
  ["minAsking", "Minimum USD ask"],
  ["maxAsking", "Maximum USD ask"],
] as const;

const usd = (cents: number) => "USD " + (cents / 100).toFixed(2);
const errorMessage = (error: unknown) =>
  error instanceof Error ? error.message : "The COMC scan could not be completed.";

export function ComcResearchScanner({ transport, savedAvailable }: {
  transport: ResearchTransport;
  savedAvailable: boolean;
}) {
  const [source, setSource] = useState<Source>("fixture");
  const [filters, setFilters] = useState(initialFilters);
  const [progress, setProgress] = useState<Progress>();
  const [starting, setStarting] = useState(false);
  const [cancelRequested, setCancelRequested] = useState(false);
  const [error, setError] = useState("");
  const phase = progress?.phase;
  const active = phase === "running" || phase === "cancelling";
  const id = progress?.id;

  useEffect(() => {
    if (!id || !active) return;
    let stopped = false;
    const timer = window.setTimeout(() => {
      void transport.poll(id, false).then((value) => {
        if (!stopped) setProgress(value);
      }, (failure: unknown) => {
        if (!stopped) {
          setError(errorMessage(failure));
          setProgress(undefined);
        }
      });
    }, 250);
    return () => {
      stopped = true;
      window.clearTimeout(timer);
    };
  }, [transport, id, active, progress]);

  function change<K extends keyof typeof filters>(field: K, value: (typeof filters)[K]) {
    setFilters((current) => ({ ...current, [field]: value }));
  }

  async function start(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setError("");
    setProgress(undefined);
    setStarting(true);
    try {
      setProgress(await transport.start({
        ...filters,
        source,
        maxCopies: filters.maxCopies === "" ? null : Number(filters.maxCopies),
        lookupCap: source === "fixture" ? Number(filters.lookupCap) : 0,
      }));
    } catch (failure) {
      setError(errorMessage(failure));
    } finally {
      setStarting(false);
    }
  }

  async function cancel() {
    if (!id) return;
    setCancelRequested(true);
    try {
      const value = await transport.poll(id, true);
      setProgress((current) =>
        current?.id === id && (current.phase === "running" || current.phase === "cancelling")
          && value.checked >= current.checked ? value : current);
    } catch (failure) {
      setError(errorMessage(failure));
    } finally {
      setCancelRequested(false);
    }
  }

  const rows = progress?.page.rows ?? [];
  const matched = rows.filter((row) => row.missing.length === 0);
  const flagged = rows.filter((row) => row.missing.length > 0);
  return (
    <section aria-label="COMC Research Scanner">
      <p><strong>Live access blocked.</strong> Scan a fixture or your saved page-one snapshot.</p>
      <form onSubmit={start}>
        <fieldset className="comc-inventory-filters" disabled={starting || active}>
          <label>Source
            <select value={source} onChange={(event) => setSource(event.target.value as Source)}>
              <option value="fixture">Fixture</option>
              <option value="saved" disabled={!savedAvailable}>Saved Recently Added page</option>
            </select>
          </label>
          <label>Rookie status
            <select value={filters.rookie} onChange={(event) => change("rookie", event.target.value as Rookie)}>
              <option value="rcOnly">RC only</option>
              <option value="rcOrRy">RC or RY</option>
              <option value="ryOnly">RY only</option>
              <option value="any">Any</option>
            </select>
          </label>
          <label>Maximum copies for sale
            <input type="number" min="0" max="1000000" value={filters.maxCopies}
              onChange={(event) => change("maxCopies", event.target.value)} />
          </label>
          {textFields.map(([field, label]) => (
            <label key={field}>{label}
              <input value={filters[field]} maxLength={200}
                onChange={(event) => change(field, event.target.value)} />
            </label>
          ))}
          <label>Serial numbering
            <select value={filters.numberedOnly ? "numbered" : "any"}
              onChange={(event) => change("numberedOnly", event.target.value === "numbered")}>
              <option value="numbered">Serial numbered only</option>
              <option value="any">Any</option>
            </select>
          </label>
          {source === "fixture" && <label>Fixture lookup cap
            <input type="number" min="0" max="500" required value={filters.lookupCap}
              onChange={(event) => change("lookupCap", event.target.value)} />
          </label>}
        </fieldset>
        <button type="submit" disabled={starting || active}>Scan Recently Added</button>{" "}
        {active && <button type="button" onClick={() => void cancel()}
          disabled={cancelRequested || phase === "cancelling"}>Cancel scan</button>}
      </form>
      {error && <p role="alert">{error}</p>}
      {starting && <p role="status">Loading Recently Added page 1…</p>}
      {progress && <>
        <p role="status">
          {phase === "cancelled" ? "Scan cancelled" : phase === "complete" ? "Scan complete"
            : phase === "cancelling" ? "Cancelling scan" : "Checking completed sales"}.
          {" "}Page 1 · {matched.length} matched · {flagged.length} flagged · {progress.page.excluded} excluded.
          {" "}{progress.checked} of {rows.length} reviewed · {progress.lookups} new {progress.page.source === "fixture" ? "fixture " : ""}lookups.
        </p>
        <p>Page captured <time dateTime={progress.page.capturedAt}>{progress.page.capturedAt}</time></p>
        {matched.length > 0 && <ResearchRows title="Matches" rows={matched} source={progress.page.source} />}
        {flagged.length > 0 && <ResearchRows title="Missing required metadata" rows={flagged} source={progress.page.source} />}
      </>}
    </section>
  );
}

function ResearchRows({ title, rows, source }: { title: string; rows: Row[]; source: Source }) {
  return <>
    <h3>{title}</h3>
    <div className="comc-inventory-table"><table>
      <thead><tr><th>Card</th><th>Rookie</th><th>Print run</th><th>Copies for sale</th>
        <th>Active ask</th><th>Completed sales</th></tr></thead>
      <tbody>{rows.map(({ card, condition, missing, result }) => {
        const { rc, ry, numbered, printRun } = card.research;
        const rookie = [rc === null ? "RC unknown" : rc ? "RC" : null,
          ry === null ? "RY unknown" : ry ? "RY" : null].filter(Boolean).join(" · ") || "None";
        return <tr key={card.sourceUrl}>
          <td>{source === "saved"
            ? <a href={card.sourceUrl} target="_blank" rel="noreferrer">{card.title}</a>
            : card.title}
            <div>{condition ?? "Listing condition unknown"}</div>
            {missing.length > 0 && <div>Unknown for filter: {missing.join(", ")}</div>}
          </td>
          <td>{rookie}</td>
          <td>{printRun ? "/" + printRun : numbered === false ? "Unnumbered" : numbered ? "Numbered · run unknown" : "Unknown"}</td>
          <td>{card.copiesForSale ?? "Unknown"}</td>
          <td>{card.format === "auction" ? "Auction" : card.askingCents === null ? "Unknown" : usd(card.askingCents)}</td>
          <td><Sales result={result} /></td>
        </tr>;
      })}</tbody>
    </table></div>
  </>;
}

function Sales({ result }: { result: Result }) {
  if (result.status === "notFetched") return <>Not fetched</>;
  if (result.status === "lookupFailed") return <>Lookup failed</>;
  if (!("observation" in result)) return null;

  const { sales, source, observedAt, condition } = result.observation;
  return <>
    {result.status === "noSalesReturned" ? "No sales returned" : <ul>
      {sales.map((sale, index) => (
        <li key={index}>{sale.soldOn} · {sale.currency} {(sale.priceCents / 100).toFixed(2)}</li>
      ))}
    </ul>}
    <small>{result.cached ? "Cached · " : ""}{condition ?? "Transaction condition unknown"} · <time dateTime={observedAt}>{observedAt}</time>
      {" · "}{source.startsWith("https://www.comc.com/")
        ? <a href={source} target="_blank" rel="noreferrer">COMC Recent Sales</a> : source}</small>
  </>;
}
