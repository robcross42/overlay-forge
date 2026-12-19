import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";

type Phase = "inventory" | "market" | "matchOwned" | "sales" | "finished";

type SalesScope = "regular" | "marketOnly" | "fullCatalogue";

type MarketStopReason = "baselineCreated" | "checkpointReached" | "endOfResults" | "repeatedPage" | "pageLimit";
type SyncProgress = {
  phase: Phase;
  salesScope: SalesScope;
  owned: number;
  unmatched: number;
  unmatchedItems: string[];
  marketPages: number;
  marketGap: boolean;
  marketBaseline: boolean;
  marketStopReason?: MarketStopReason | null;
  marketMatchedListings?: number | null;
  marketCheckpointListings?: number | null;
  rateLimit?: { attempt: number; retryAtMs: number } | null;
  salesPending: number;
  salesChecked: number;
  salesUnchanged: number;
  salesEmpty: number;
  salesAdded: number;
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

export function ComcSync({ sessionId, onProgress }: {
  sessionId: string;
  onProgress: (progress: SyncProgress) => void;
}) {
  const [status, setStatus] = useState<SyncStatus>();
  const [error, setError] = useState("");
  const [pending, setPending] = useState(false);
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

  async function perform(action: "start" | "stop", salesScope?: SalesScope) {
    if (actionPending.current) return;
    actionPending.current = true;
    setPending(true);
    setError("");
    const request = ++requestVersion.current;
    try {
      const next = action === "start"
        ? await invoke<SyncStatus>("hockey_sync_start", { sessionId, salesScope })
        : await invoke<SyncStatus>("hockey_sync_stop", { sessionId });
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
  const previousRun = progress && (progress.owned || progress.marketPages || progress.salesChecked);
  const incomplete = progress && (progress.marketGap || progress.unmatched > 0);
  const resumable = progress && progress.phase !== "finished";
  const phaseLabel = progress?.salesScope === "marketOnly" && progress.phase === "matchOwned"
    ? "Preparing sales checks"
    : progress && labels[progress.phase];
  return <section aria-label="COMC sync">
    <button type="button" disabled={running || pending || !progress} onClick={() => void perform("start", resumable ? progress.salesScope : "regular")}>
      {resumable ? "Resume COMC sync" : "Sync COMC"}
    </button>{" "}
    {progress?.phase === "finished" && <>
      <button type="button" disabled={running || pending}
        onClick={() => void perform("start", "marketOnly")}>Market only</button>{" "}
      <button type="button" disabled={running || pending}
        onClick={() => void perform("start", "fullCatalogue")}>Full catalogue scan</button>
    </>}
    {running && <button type="button" disabled={stopping || pending} onClick={() => void perform("stop")}>
      {stopping ? "Stopping after current step…" : "Stop after current step"}
    </button>}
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
      <p>{progress.phase === "finished" && incomplete ? "Sync finished with gaps" : phaseLabel}.
        {progress.phase !== "finished" && !running ? " Progress saved." : ""}</p>
      <p>{progress.salesScope !== "marketOnly" && <>{progress.owned.toLocaleString()} owned copies · </>}
        {progress.marketPages} Recently Added {progress.marketPages === 1 ? "page" : "pages"} read · {
        progress.salesChecked.toLocaleString()} sales checks · {progress.salesPending.toLocaleString()} pending</p>
      <p>{progress.salesUnchanged.toLocaleString()} unchanged · {progress.salesEmpty.toLocaleString()} with no sales · {progress.salesAdded.toLocaleString()} new sale rows</p>
      {progress.unmatched > 0 && <p>{progress.unmatched.toLocaleString()} owned copies awaiting a catalogue match.</p>}
      {progress.unmatchedItems.length > 0 && <details>
        <summary>Unmatched Item IDs{progress.unmatched > progress.unmatchedItems.length ? " (first 20)" : ""}</summary>
        <p>{progress.unmatchedItems.join(", ")}</p>
      </details>}
      <p>Last saved progress {new Date(progress.updatedAt.replace(" ", "T") + "Z").toLocaleString()}.</p>
      {progress.marketStopReason ? <p>{marketStopLabels[progress.marketStopReason]}
        {progress.marketGap && (progress.marketCheckpointListings ?? 0) > 0 && " The previous checkpoint was not reached."}</p>
        : progress.marketBaseline ? <p>{marketStopLabels.baselineCreated}</p>
        : progress.marketGap && <p>Recently Added did not reach the previous checkpoint.</p>}
      {progress.marketMatchedListings != null && (progress.marketCheckpointListings ?? 0) > 0 &&
        <p>Matched {progress.marketMatchedListings} of {progress.marketCheckpointListings} listings from the previous checkpoint.</p>}
    </div>}
  </section>;
}
