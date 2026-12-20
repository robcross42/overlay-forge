import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import { ComcSearchPanel } from "./ComcSearchPanel";
import { newSearchCriteria, type SearchCriteria, type SearchSelection } from "./comcSearch";

type Phase = "inventory" | "market" | "matchOwned" | "sales" | "finished";

type SalesScope = "regular" | "marketOnly" | "fullCatalogue";

type MarketStopReason = "baselineCreated" | "checkpointReached" | "endOfResults" | "repeatedPage" | "pageLimit";
type SearchProgress = {
  label: string;
  path: string;
  pages: number;
  done: boolean;
  targeted: boolean;
  stopReason?: MarketStopReason | null;
  matchedListings: number;
  checkpointListings: number;
  gap: boolean;
  listings: number;
  salesChecked: number;
  salesPending: number;
  salesBelowMinimum?: number;
  salesAboveMaximum?: number;
  salesDeferredPrice?: number;
};

type SyncProgress = {
  phase: Phase;
  endedEarly?: boolean;
  salesScope: SalesScope;
  owned: number;
  unmatched: number;
  unmatchedItems: string[];
  unmatchedAuctions?: number;
  marketPages: number;
  pageLimit?: number;
  searches?: SearchProgress[];
  marketGap: boolean;
  marketBaseline: boolean;
  marketStopReason?: MarketStopReason | null;
  marketMatchedListings?: number | null;
  marketCheckpointListings?: number | null;
  rateLimit?: { attempt: number; retryAtMs: number } | null;
  salesPending: number;
  salesRemainingAtEnd?: number;
  salesChecked: number;
  salesUnchanged: number;
  salesEmpty: number;
  salesAdded: number;
  salesBelowMinimum?: number;
  salesAboveMaximum?: number;
  salesDeferredPrice?: number;
  startedAt: string;
  updatedAt: string;
};

type SyncStatus = {
  progress: SyncProgress;
  running: boolean;
  stopping: boolean;
  retryAttempt: number;
  retryAtMs: number | null;
  message: string | null;
};

const labels: Record<Phase, string> = {
  inventory: "Reading owned inventory",
  market: "Reading Recently Added hockey listings",
  matchOwned: "Matching owned copies to the COMC catalogue",
  sales: "Checking Recent Sales",
  finished: "Sync finished",
};

const searchStopLabels: Record<MarketStopReason, string> = {
  baselineCreated: "Baseline created",
  checkpointReached: "Checkpoint reached",
  endOfResults: "End of results",
  repeatedPage: "Repeated page",
  pageLimit: "Page limit reached",
};

const marketStopLabels: Record<MarketStopReason, string> = {
  baselineCreated: "This run established the Recently Added baseline.",
  checkpointReached: "Recently Added reached the previous checkpoint.",
  endOfResults: "Recently Added reached the end of the results.",
  repeatedPage: "Recently Added returned listings already read in this run.",
  pageLimit: "Recently Added reached the page limit.",
};

function errorMessage(cause: unknown) {
  return typeof cause === "string" ? cause : "COMC sync could not continue.";
}

export function ComcSync({ sessionId, revision, requestedCriteria, onProgress, onViewResults }: {
  sessionId: string;
  revision: number;
  requestedCriteria?: SearchCriteria;
  onViewResults: (criteria: SearchCriteria) => void;
  onProgress: (progress: SyncProgress) => void;
}) {
  const [status, setStatus] = useState<SyncStatus>();
  const [error, setError] = useState("");
  const [pending, setPending] = useState(false);
  const [pageLimitInput, setPageLimitInput] = useState("25");
  const pageLimit = Number(pageLimitInput);
  const validPageLimit = Number.isInteger(pageLimit) && pageLimit >= 1 && pageLimit <= 100;
  const [now, setNow] = useState(Date.now);
  const actionPending = useRef(false);
  const requestVersion = useRef(0);
  const previousProgress = useRef<SyncProgress | undefined>(undefined);
  const progressChanged = useRef(onProgress);
  progressChanged.current = onProgress;

  function apply(next: SyncStatus) {
    const previous = previousProgress.current;
    previousProgress.current = next.progress;
    setStatus(next);
    setNow(Date.now());
    setError("");
    if (previous && next.progress.phase === "finished" &&
        (previous.phase !== "finished" || previous.startedAt !== next.progress.startedAt)) {
      progressChanged.current(next.progress);
    }
  }

  useEffect(() => {
    let active = true;
    let timer: number | undefined;
    previousProgress.current = undefined;
    actionPending.current = false;
    setStatus(undefined);
    setPending(false);
    setError("");
    async function refresh() {
      if (!actionPending.current) {
        const request = ++requestVersion.current;
        try {
          const next = await invoke<SyncStatus>("hockey_sync_status", { sessionId });
          if (active && request === requestVersion.current) apply(next);
        } catch (cause) {
          if (active && request === requestVersion.current) setError(errorMessage(cause));
        }
      }
      if (active) timer = window.setTimeout(refresh, 1_000);
    }
    void refresh();
    return () => {
      active = false;
      ++requestVersion.current;
      if (timer !== undefined) window.clearTimeout(timer);
    };
  }, [sessionId]);

  async function perform(action: "start" | "stop" | "end", salesScope?: SalesScope, selection?: SearchSelection) {
    if (actionPending.current) return;
    const newRun = action === "start" && previousProgress.current?.phase === "finished";
    if (newRun && !validPageLimit) return;
    actionPending.current = true;
    setPending(true);
    setError("");
    const request = ++requestVersion.current;
    try {
      const next = action === "start"
        ? await invoke<SyncStatus>("hockey_sync_start", { sessionId, salesScope, selection,
            options: newRun ? { pageLimit } : undefined,
          })
        : await invoke<SyncStatus>(action === "end" ? "hockey_sync_end" : "hockey_sync_stop", { sessionId });
      if (request === requestVersion.current) apply(next);
    } catch (cause) {
      if (request === requestVersion.current) setError(errorMessage(cause));
    } finally {
      if (request === requestVersion.current) {
        actionPending.current = false;
        setPending(false);
      }
    }
  }

  const progress = status?.progress;
  const running = status?.running ?? false;
  const stopping = status?.stopping ?? false;
  const rateLimitAt = progress?.rateLimit?.retryAtMs ?? 0;
  const retryAt = status?.retryAtMs ?? 0;
  const deadline = Math.max(rateLimitAt, retryAt);
  useEffect(() => {
    if (!deadline) return;
    setNow(Date.now());
    const timer = window.setInterval(() => {
      const current = Date.now();
      setNow(current);
      if (current >= deadline) window.clearInterval(timer);
    }, 250);
    return () => window.clearInterval(timer);
  }, [deadline]);

  const rateLimitSeconds = Math.max(0, Math.ceil((rateLimitAt - now) / 1000));
  const retrySeconds = Math.max(0, Math.ceil((retryAt - now) / 1000));
  const searches = progress?.searches ?? [];
  const previousRun = progress && (progress.owned || progress.marketPages || progress.salesChecked || progress.salesDeferredPrice || searches.length);
  const incomplete = progress && (progress.marketGap || progress.unmatched > 0 || (progress.unmatchedAuctions ?? 0) > 0);
  const resumable = progress && progress.phase !== "finished";
  const activeRun = running || resumable;
  const canEnd = progress?.phase === "sales" && !running && !stopping;
  const savedPageLimit = progress?.pageLimit ?? 100;
  const phaseLabel = progress?.salesScope === "marketOnly" && progress.phase === "matchOwned"
    ? "Preparing sales checks"
    : progress?.phase === "market" && searches.length > 0
      ? "Reading COMC search listings" : progress && labels[progress.phase];
  return <section aria-label="COMC sync">
    <section className="panel" aria-label="Overall sync and progress">
      <h2>COMC sync</h2>
      <div className="hockey-page-limit">
        <label>Discovery pages per search
          <input type="number" min={1} max={100} step={1}
            value={activeRun ? savedPageLimit : pageLimitInput}
            disabled={!!activeRun || pending}
            aria-invalid={!activeRun && !validPageLimit}
            aria-describedby="hockey-page-limit-help"
            onChange={event => setPageLimitInput(event.target.value)} />
        </label>
        <small id="hockey-page-limit-help">{activeRun
          ? "The current run keeps its saved page limit."
          : "Choose 1–100 pages for each discovery search in the next run."}</small>
      </div>
      {!activeRun && !validPageLimit && <p role="alert">Enter a whole-number page limit from 1 to 100.</p>}
      <div className="comc-inventory-actions">
        <button type="button" disabled={running || pending || !progress || (!resumable && !validPageLimit)} onClick={() => void perform("start", resumable ? progress.salesScope : "regular")}>
          {resumable ? "Resume COMC sync" : "Sync COMC"}
        </button>{" "}
        {progress?.phase === "finished" && <>
          <button type="button" disabled={running || pending || !validPageLimit}
            onClick={() => void perform("start", "marketOnly")}>Market only</button>{" "}
          <button type="button" disabled={running || pending || !validPageLimit}
            onClick={() => void perform("start", "fullCatalogue")}>Full catalogue scan</button>
        </>}
        {running && <button type="button" disabled={stopping || pending} onClick={() => void perform("stop")}>
          {stopping ? "Stopping after current step…" : "Stop after current step"}
        </button>}
        {canEnd && <button type="button" disabled={pending} onClick={() => void perform("end")}>
          End sync early
        </button>}
        <button type="button" onClick={() => onViewResults(newSearchCriteria(null))}>View overall results</button>
      </div>
      {canEnd && <small className="muted">End sync early saves the unfinished cards for later targeted scans and allows a new scan to start.</small>}
      <p className="muted">Overall sync reads Buy Now Recently Added pages from 2020 onward. A regular sync also checks owned inventory across all years.</p>
      <p className="muted">When a market card’s latest sale is below $1 or above $250, sync saves the first Recent Sales page and defers that card’s market rechecks for seven days. Owned cards and full catalogue sales checks follow the normal history rules.</p>
      {error && <p role="alert">{error}</p>}
      {status?.message && <p role={running ? "status" : "alert"}>
        {status.message}
        {running && status.retryAttempt > 0 && <> Retry {status.retryAttempt} of 3{retrySeconds > 0 ? ` in ${retrySeconds}s` : " now"}.</>}
        {running && status.retryAttempt === 0 && retrySeconds > 0 && ` Retrying in ${retrySeconds}s.`}
        {!running && retrySeconds > 0 && ` Retry available in ${retrySeconds}s.`}
      </p>}
      {progress?.rateLimit && rateLimitSeconds > 0 && <p role="status">
        COMC returned HTTP 429. {running ? "Retrying" : "Rate-limit cooldown ends"} in {rateLimitSeconds}s
        {progress.rateLimit.attempt > 1 ? ` (attempt ${progress.rateLimit.attempt})` : ""}.
      </p>}
      {progress && (running || previousRun || progress.phase !== "finished") && <div role="status">
        {progress.salesScope === "fullCatalogue" && <p>Full catalogue scan</p>}
        {progress.salesScope === "marketOnly" && <p>Market only. Inventory refresh and owned-only sales checks skipped.</p>}
        <p>{progress.endedEarly ? "Sync ended early" : progress.phase === "finished" && incomplete ? "Sync finished with gaps" : phaseLabel}.
          {progress.phase !== "finished" && !running ? " Progress saved." : ""}</p>
        <p>{progress.salesScope !== "marketOnly" && <>{progress.owned.toLocaleString()} owned copies · </>}
          {searches.length > 0 ? `${progress.marketPages} search pages` : `${progress.marketPages} / ${savedPageLimit} Recently Added pages`} read · {
          progress.salesChecked.toLocaleString()} sales checks · {progress.salesPending.toLocaleString()} pending</p>
        {progress.endedEarly && <p>{(progress.salesRemainingAtEnd ?? 0).toLocaleString()} unfinished sales checks saved for later.</p>}
        <p>{progress.salesUnchanged.toLocaleString()} unchanged · {progress.salesEmpty.toLocaleString()} with no sales · {progress.salesAdded.toLocaleString()} new sale rows</p>
        <p>{(progress.salesBelowMinimum ?? 0).toLocaleString()} checked below $1 · {(progress.salesAboveMaximum ?? 0).toLocaleString()} checked above $250 · {(progress.salesDeferredPrice ?? 0).toLocaleString()} deferred until recheck</p>
        {progress.unmatched > 0 && <p>{progress.unmatched.toLocaleString()} owned copies awaiting a catalogue match.</p>}
        {!!progress.unmatchedAuctions && <p>{progress.unmatchedAuctions.toLocaleString()} auction catalogue matches unresolved.</p>}
        {progress.unmatchedItems.length > 0 && <details>
          <summary>Unmatched Item IDs{progress.unmatched > progress.unmatchedItems.length ? " (first 20)" : ""}</summary>
          <p>{progress.unmatchedItems.join(", ")}</p>
        </details>}
        <p>Last saved progress {new Date(progress.updatedAt.replace(" ", "T") + "Z").toLocaleString()}.</p>
        {searches.length > 0 && <ul className="hockey-search-progress">
          {searches.map(search => <li key={search.path}>
            <strong>{search.label}</strong> · {search.pages} / {savedPageLimit} pages read
            {search.stopReason ? ` · ${searchStopLabels[search.stopReason]}` : search.done ? " · Complete" : ""}
            {search.gap && " · Gap"}
            <small>{search.listings.toLocaleString()} listings · {search.salesChecked.toLocaleString()} sales checked · {search.salesPending.toLocaleString()} {progress.endedEarly ? "left unfinished" : "pending"}</small>
            <small>{(search.salesBelowMinimum ?? 0).toLocaleString()} checked below $1 · {(search.salesAboveMaximum ?? 0).toLocaleString()} checked above $250 · {(search.salesDeferredPrice ?? 0).toLocaleString()} deferred by price</small>
            {search.checkpointListings > 0 && <small>{search.matchedListings} of {search.checkpointListings} checkpoint listings found</small>}
            <small><a href={`https://www.comc.com${search.path}`} target="_blank" rel="noreferrer">{search.path}</a></small>
          </li>)}
        </ul>}
        {searches.length === 0 && (progress.marketStopReason ? <p>{marketStopLabels[progress.marketStopReason]}
          {progress.marketGap && (progress.marketCheckpointListings ?? 0) > 0 && " The previous checkpoint was not reached."}</p>
          : progress.marketBaseline ? <p>{marketStopLabels.baselineCreated}</p>
          : progress.marketGap && <p>Recently Added did not reach the previous checkpoint.</p>)}
        {searches.length === 0 && progress.marketMatchedListings != null && (progress.marketCheckpointListings ?? 0) > 0 &&
          <p>Matched {progress.marketMatchedListings} of {progress.marketCheckpointListings} listings from the previous checkpoint.</p>}
      </div>}
    </section>
    <ComcSearchPanel key={sessionId} sessionId={sessionId} revision={revision} requestedCriteria={requestedCriteria}
      canStart={!!progress && progress.phase === "finished" && !running && !pending}
      pageLimit={activeRun ? savedPageLimit : validPageLimit ? pageLimit : null}
      onStart={selection => void perform("start", selection.includeBroad ? "regular" : "marketOnly", selection)}
      onViewResults={onViewResults} />
  </section>;
}
