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
  salesPending: number;
  salesChecked: number;
  salesUnchanged: number;
  salesEmpty: number;
  salesAdded: number;
  startedAt: string;
  updatedAt: string;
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
  const [progress, setProgress] = useState<SyncProgress>();
  const [running, setRunning] = useState(false);
  const [error, setError] = useState("");
  const stop = useRef(false);

  useEffect(() => {
    let active = true;
    void invoke<SyncProgress>("hockey_sync_status", { sessionId }).then(
      status => { if (active) setProgress(status); },
      cause => { if (active) setError(errorMessage(cause)); },
    );
    return () => { active = false; stop.current = true; };
  }, [sessionId]);

  async function run(salesScope: SalesScope) {
    stop.current = false;
    setRunning(true);
    setError("");
    try {
      let start = true;
      while (!stop.current) {
        const status = await invoke<SyncProgress>("hockey_sync_step", { sessionId, start, salesScope });
        setProgress(status);
        onProgress(status);
        if (status.phase === "finished") break;
        start = false;
      }
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setRunning(false);
    }
  }

  const previousRun = progress && (progress.owned || progress.marketPages || progress.salesChecked);
  const incomplete = progress && (progress.marketGap || progress.unmatched > 0);
  const resumable = progress && progress.phase !== "finished";
  const phaseLabel = progress?.salesScope === "marketOnly" && progress.phase === "matchOwned"
    ? "Preparing sales checks"
    : progress && labels[progress.phase];
  return <section aria-label="COMC sync">
    <button type="button" disabled={running || !progress} onClick={() => void run(resumable ? progress.salesScope : "regular")}>
      {resumable ? "Resume COMC sync" : "Sync COMC"}
    </button>{" "}
    {progress?.phase === "finished" && <>
      <button type="button" disabled={running}
        onClick={() => void run("marketOnly")}>Market only</button>{" "}
      <button type="button" disabled={running}
        onClick={() => void run("fullCatalogue")}>Full catalogue scan</button>
    </>}
    {running && <button type="button" onClick={() => { stop.current = true; }}>Stop after current step</button>}
    {error && <p role="alert">{error}</p>}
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
