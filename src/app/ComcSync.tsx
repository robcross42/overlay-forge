import type { HockeyTransport } from "./hockeyTransport";
import { useEffect, useRef, useState } from "react";
import { ComcSearchPanel } from "./ComcSearchPanel";
import { activityDraft, ComcActivitySettings, readActivitySettings, type ActivitySettings } from "./ComcActivitySettings";
import { ComcRunReport, type RunSummary, type SalesScope } from "./ComcRunReport";
import { WatchlistClient } from "./watchlistClient";
import { ComcWatchlist } from "./ComcWatchlist";
import { newSearchCriteria, observedTime, searchError, type SearchResultTarget, type SearchSelection } from "./comcSearch";

type Phase = "inventory" | "market" | "matchOwned" | "sales" | "finished";

type MarketStopReason = "baselineCreated" | "checkpointReached" | "endOfResults" | "repeatedPage" | "pageLimit";
type ActivityProgress = {
  salesInactive?: number;
  salesNoRecorded?: number;
  salesLowVolume?: number;
  salesDeferredActivity?: number;
};

type SearchProgress = ActivityProgress & {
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

type SyncProgress = ActivityProgress & {
  phase: Phase;
  endedEarly?: boolean;
  salesScope: SalesScope;
  owned: number;
  unmatched: number;
  unmatchedItems: string[];
  unmatchedAuctions?: number;
  marketPages: number;
  pageLimit?: number;
  activity?: ActivitySettings | null;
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
  salesSkips?: number;
  recentSalesSkips?: { catalogId: string; reason: "fetchTimedOut" | "notFound" | "gone" }[];
  salesAdded: number;
  salesBelowMinimum?: number;
  salesAboveMaximum?: number;
  salesDeferredPrice?: number;
  startedAt: string;
  updatedAt: string;
};

type SyncStatus = {
  progress: SyncProgress;
  summary?: RunSummary;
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

const salesSkipLabels = {
  fetchTimedOut: "Fetch timed out",
  notFound: "HTTP 404 · Card not found",
  gone: "HTTP 410 · Card no longer available",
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

function activitySummary(progress: ActivityProgress) {
  return [
    `${(progress.salesInactive ?? 0).toLocaleString()} inactive on check`,
    `${(progress.salesNoRecorded ?? 0).toLocaleString()} with no recorded sales on check`,
    `${(progress.salesLowVolume ?? 0).toLocaleString()} low volume on check`,
    `${(progress.salesDeferredActivity ?? 0).toLocaleString()} cached activity deferrals`,
  ].join(" · ");
}

export function ComcSync({ watchlist, onViewSales, transport, revision, requestedSearch, onProgress, onNotice, onViewResults }: {
  watchlist: boolean;
  onViewSales: (url: string) => void;
  transport: HockeyTransport;
  revision: number;
  requestedSearch?: SearchResultTarget;
  onViewResults: (target: SearchResultTarget) => void;
  onProgress: (progress: SyncProgress) => void;
  onNotice: (message: string) => void;
}) {
  const [status, setStatus] = useState<SyncStatus>();
  const [actionError, setActionError] = useState("");
  const [error, setError] = useState("");
  const [pending, setPending] = useState(false);
  const [pageLimitInput, setPageLimitInput] = useState("25");
  const [activityInput, setActivityInput] = useState(() => activityDraft());
  const activitySettings = readActivitySettings(activityInput);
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
    const newProgress = !previous || previous.startedAt !== next.progress.startedAt ||
      (previous.phase === "finished" && next.progress.phase !== "finished");
    if (newProgress && next.progress.salesScope !== "watchlist" && next.progress.salesScope !== "discovery" && next.progress.activity) setActivityInput(activityDraft(next.progress.activity));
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
    setActivityInput(activityDraft());
    setError("");
    async function refresh() {
      if (!actionPending.current) {
        const request = ++requestVersion.current;
        try {
          const next = await transport.command<SyncStatus>("hockey_sync_status");
          if (active && request === requestVersion.current) apply(next);
        } catch (cause) {
          if (active && request === requestVersion.current) {
            setStatus(undefined);
            setError(searchError(cause, "COMC sync could not continue."));
          }
        }
      }
      if (active) timer = window.setTimeout(refresh, previousProgress.current?.phase === "finished" ? 5000 : 1000);
    }
    void refresh();
    return () => {
      active = false;
      ++requestVersion.current;
      if (timer !== undefined) window.clearTimeout(timer);
    };
  }, [transport]);

  async function perform(action: "start" | "stop" | "end" | "status", salesScope?: SalesScope, selection?: SearchSelection) {
    if (actionPending.current) return;
    const newRun = action === "start" && previousProgress.current?.phase === "finished";
    const targeted = salesScope === "watchlist" || salesScope === "discovery";
    if (newRun && ((salesScope !== "discovery" && !validPageLimit) || (!targeted && !activitySettings))) return;
    actionPending.current = true;
    setPending(true);
    setActionError("");
    const request = ++requestVersion.current;
    try {
      const next = action === "start"
        ? await transport.command<SyncStatus>("hockey_sync_start", { salesScope, selection,
            options: newRun ? { pageLimit: salesScope === "discovery" ? 1 : pageLimit,
              activity: targeted ? undefined : activitySettings } : undefined,
          })
        : await transport.command<SyncStatus>(action === "end" ? "hockey_sync_end" : action === "status" ? "hockey_sync_status" : "hockey_sync_stop");
      if (request === requestVersion.current) apply(next);
    } catch (cause) {
      if (request === requestVersion.current) setActionError(searchError(cause, "COMC sync could not continue."));
    } finally {
      if (request === requestVersion.current) {
        actionPending.current = false;
        setPending(false);
      }
    }
  }

  const progress = status?.progress;
  const running = !!status?.running || status?.summary?.state === "queued";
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
  const previousRun = progress && (progress.owned || progress.marketPages || progress.salesChecked || progress.salesDeferredPrice || progress.salesDeferredActivity || searches.length);
  const incomplete = progress && (progress.marketGap || progress.unmatched > 0 || (progress.unmatchedAuctions ?? 0) > 0);
  const resumable = progress && progress.phase !== "finished";
  const activeRun = running || resumable;
  const validDiscoverySettings = validPageLimit && activitySettings !== null;
  const canEnd = resumable && !running && !stopping;
  const targeted = progress?.salesScope === "watchlist" || progress?.salesScope === "discovery";
  const startUnavailableReason = !progress ? "Checking the COMC sync status…"
    : running || stopping ? "A COMC sync is running. You can start another scan when it finishes."
    : resumable ? "Resume or end the paused sync before starting another scan."
    : pending ? "Waiting for the COMC sync command to finish…" : undefined;
  const savedPageLimit = progress?.pageLimit ?? 100;
  const phaseLabel = (targeted || progress?.salesScope === "marketOnly") && progress?.phase === "matchOwned"
    ? "Preparing sales checks"
    : progress?.phase === "market" && searches.length > 0
      ? "Reading COMC search listings" : progress && labels[progress.phase];
  return <section aria-label="COMC sync">
    <section className="panel" aria-label="Overall sync and progress">
      <h2>{watchlist ? "Player watchlist" : "COMC sync"}</h2>
      {status?.summary && <ComcRunReport summary={status.summary} progress={status.progress} />}
      {progress?.phase === "finished" && incomplete && !progress.endedEarly && <p role="status">Last scan finished with gaps. Open scan details for coverage.</p>}
      <div className="hockey-page-limit">
        <label>Pages per search
          <input type="number" min={1} max={100} step={1}
            value={activeRun ? savedPageLimit : pageLimitInput}
            disabled={!!activeRun || pending}
            aria-invalid={!activeRun && !validPageLimit}
            aria-describedby="hockey-page-limit-help"
            onChange={event => setPageLimitInput(event.target.value)} />
        </label>
        <small id="hockey-page-limit-help">{activeRun
          ? "The current run keeps its saved page limit."
          : watchlist ? "Watchlist combines all-year Buy Now Recently Added pages with saved listings. Discovery reads one page."
          : "Choose 1–100 pages for each discovery search in the next run."}</small>
      </div>
      {!activeRun && !validPageLimit && <p role="alert">Enter a whole-number page limit from 1 to 100.</p>}
      {!watchlist && !(activeRun && targeted) && <ComcActivitySettings draft={activeRun && progress?.activity ? activityDraft(progress.activity) : activityInput}
        locked={!!activeRun || pending || !progress}
        activeRun={!!activeRun}
        legacy={!!activeRun && !progress?.activity}
        onChange={setActivityInput} />}
      {!watchlist && !activeRun && !activitySettings && <p role="alert">Use 0–365 days for inactivity and no recorded sales, 1–365 days for activity cooldown and lookback, and 0–1,000 minimum sales.</p>}
      <div className="comc-inventory-actions">
        {(!watchlist || resumable) && <button type="button" disabled={running || pending || !progress || (!resumable && !validDiscoverySettings)} onClick={() => void perform("start", resumable ? progress.salesScope : "regular")}>
          {resumable ? "Resume COMC sync" : "Sync COMC"}
        </button>}
        {!watchlist && progress?.phase === "finished" && <>
          <button type="button" disabled={running || pending || !validDiscoverySettings}
            onClick={() => void perform("start", "marketOnly")}>Market only</button>{" "}
          <button type="button" disabled={running || pending || !validDiscoverySettings}
            onClick={() => void perform("start", "fullCatalogue")}>Full catalogue scan</button>
        </>}
        {running && <button type="button" disabled={stopping || pending} onClick={() => void perform("stop")}>
          {stopping ? "Stopping after current step…" : "Pause after current step"}
        </button>}
        {canEnd && <button type="button" disabled={pending} onClick={() => void perform("end")}>
          Cancel scan
        </button>}
        <button type="button" data-hockey-local disabled={pending} onClick={() => void perform("status")}>Refresh status</button>
        {!watchlist && <button type="button" onClick={() => onViewResults({ criteria: newSearchCriteria(null) })}>View overall results</button>}
      </div>
      {canEnd && <small className="muted">Cancel keeps captured data and releases the scan. You cannot resume it afterward.</small>}
      {!watchlist && <><p className="muted">Overall sync reads Buy Now Recently Added pages from 2020 onward. A regular sync also checks owned inventory across all years.</p>
      <p className="muted">When a market card’s latest sale is below $1 or above $250, sync saves the first Recent Sales page and defers that card’s market rechecks for seven days. Owned cards and full catalogue sales checks follow the normal history rules for both price and activity.</p></>}
      {actionError && <p role="alert">{actionError}</p>}
      {error && <p role="alert">{error}</p>}
      {status?.message && <p role={running || status.summary?.category === "user" ? "status" : "alert"}>
        {status.message}
        {running && status.retryAttempt > 0 && <> Retry {status.retryAttempt} of 3{retrySeconds > 0 ? ` in ${retrySeconds}s` : " now"}.</>}
        {running && status.retryAttempt === 0 && retrySeconds > 0 && ` Retrying in ${retrySeconds}s.`}
        {!running && retrySeconds > 0 && ` Retry available in ${retrySeconds}s.`}
      </p>}
      {progress?.rateLimit && rateLimitSeconds > 0 && <p role="status">
        COMC returned HTTP 429. {running ? "Retrying" : "Rate-limit cooldown ends"} in {rateLimitSeconds}s
        {progress.rateLimit.attempt > 1 ? ` (attempt ${progress.rateLimit.attempt})` : ""}.
      </p>}
      {progress && (running || previousRun || progress.phase !== "finished") && <details>
        <summary>{progress.endedEarly ? "Cancelled" : phaseLabel} · Scan details</summary>
        {progress.salesScope === "fullCatalogue" && <p>Full catalogue scan</p>}
        {progress.salesScope === "marketOnly" && <p>Market only. Inventory refresh and owned-only sales checks skipped.</p>}
        <p>{progress.endedEarly ? "Sync ended early" : progress.phase === "finished" && incomplete ? "Sync finished with gaps" : phaseLabel}.
          {progress.phase !== "finished" && !running ? " Progress saved." : ""}</p>
        <p>{!targeted && progress.salesScope !== "marketOnly" && <>{progress.owned.toLocaleString()} owned copies · </>}
          {searches.length > 0 ? `${progress.marketPages} search pages` : `${progress.marketPages} / ${savedPageLimit} Recently Added pages`} read · {
          progress.salesChecked.toLocaleString()} sales checks · {progress.salesPending.toLocaleString()} pending</p>
        {progress.endedEarly && <p>{(progress.salesRemainingAtEnd ?? 0).toLocaleString()} unfinished sales checks saved for later.</p>}
        <p>{progress.salesUnchanged.toLocaleString()} unchanged · {progress.salesEmpty.toLocaleString()} with no sales · {progress.salesAdded.toLocaleString()} new sale rows</p>
        {!!progress.salesSkips && <details>
          <summary>{progress.salesSkips.toLocaleString()} sales checks skipped after retries</summary>
          <ul>{progress.recentSalesSkips?.map((skip, index) => <li key={skip.catalogId + "-" + index}>
            COMC catalogue ID {skip.catalogId} · {salesSkipLabels[skip.reason]}
          </li>)}</ul>
          {progress.salesSkips > (progress.recentSalesSkips?.length ?? 0) && <p>Showing the most recent skips.</p>}
        </details>}
        {!targeted && <p>{(progress.salesBelowMinimum ?? 0).toLocaleString()} checked below $1 · {(progress.salesAboveMaximum ?? 0).toLocaleString()} checked above $250 · {(progress.salesDeferredPrice ?? 0).toLocaleString()} deferred by price</p>}
        {!targeted && progress.activity && <p>{activitySummary(progress)}</p>}
        {progress.unmatched > 0 && <p>{progress.unmatched.toLocaleString()} owned copies awaiting a catalogue match.</p>}
        {!!progress.unmatchedAuctions && <p>{progress.unmatchedAuctions.toLocaleString()} auction catalogue matches unresolved.</p>}
        {progress.unmatchedItems.length > 0 && <details>
          <summary>Unmatched Item IDs{progress.unmatched > progress.unmatchedItems.length ? " (first 20)" : ""}</summary>
          <p>{progress.unmatchedItems.join(", ")}</p>
        </details>}
        <p>Last saved progress {observedTime(progress.updatedAt).toLocaleString()}.</p>
        {searches.length > 0 && <details>
          <summary>Per-search progress</summary>
          <ul className="hockey-search-progress">
            {searches.map(search => <li key={search.path}>
              <strong>{search.label}</strong> · {search.pages} / {savedPageLimit} pages read
              {search.stopReason ? ` · ${searchStopLabels[search.stopReason]}` : search.done ? " · Complete" : ""}
              {search.gap && " · Gap"}
              <small>{search.listings.toLocaleString()} listings · {search.salesChecked.toLocaleString()} sales checked · {search.salesPending.toLocaleString()} {progress.endedEarly ? "left unfinished" : "pending"}</small>
              {!targeted && <small>{(search.salesBelowMinimum ?? 0).toLocaleString()} checked below $1 · {(search.salesAboveMaximum ?? 0).toLocaleString()} checked above $250 · {(search.salesDeferredPrice ?? 0).toLocaleString()} deferred by price</small>}
              {!targeted && progress.activity && <small>{activitySummary(search)}</small>}
              {search.checkpointListings > 0 && <small>{search.matchedListings} of {search.checkpointListings} checkpoint listings found</small>}
              <small><a href={`https://www.comc.com${search.path}`} target="_blank" rel="noreferrer">{search.path}</a></small>
            </li>)}
          </ul>
        </details>}
        {searches.length === 0 && (progress.marketStopReason ? <p>{marketStopLabels[progress.marketStopReason]}
          {progress.marketGap && (progress.marketCheckpointListings ?? 0) > 0 && " The previous checkpoint was not reached."}</p>
          : progress.marketBaseline ? <p>{marketStopLabels.baselineCreated}</p>
          : progress.marketGap && <p>Recently Added did not reach the previous checkpoint.</p>)}
        {searches.length === 0 && progress.marketMatchedListings != null && (progress.marketCheckpointListings ?? 0) > 0 &&
          <p>Matched {progress.marketMatchedListings} of {progress.marketCheckpointListings} listings from the previous checkpoint.</p>}
      </details>}
    </section>
    <div id="hockey-watchlist" hidden={!watchlist} data-hockey-local>
      <ComcWatchlist transport={transport} revision={revision} visible={watchlist}
        startUnavailableReason={startUnavailableReason} validPageLimit={validPageLimit}
        onStart={scope => void perform("start", scope)} onViewSales={onViewSales} />
    </div>
    <div id="hockey-scan" hidden={watchlist}>
      <ComcSearchPanel transport={transport} revision={revision} requestedSearch={requestedSearch}
        startUnavailableReason={startUnavailableReason}
        pageLimit={activeRun ? savedPageLimit : validPageLimit ? pageLimit : null}
        activityValid={activitySettings !== null}
        onStart={selection => void perform("start", selection.includeBroad ? "regular" : "marketOnly", selection)}
        onViewResults={onViewResults} />
    </div>
  </section>;
}
