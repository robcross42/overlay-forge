import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";

type Phase = "inventory" | "market" | "matchOwned" | "sales" | "finished";

type SyncProgress = {
  phase: Phase;
  owned: number;
  unmatched: number;
  unmatchedItems: string[];
  marketPages: number;
  marketGap: boolean;
  marketBaseline: boolean;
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

  async function run() {
    stop.current = false;
    setRunning(true);
    setError("");
    try {
      let start = true;
      while (!stop.current) {
        const status = await invoke<SyncProgress>("hockey_sync_step", { sessionId, start });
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
  return <section aria-label="COMC sync">
    <button type="button" disabled={running} onClick={() => void run()}>
      {progress && progress.phase !== "finished" ? "Resume COMC sync" : "Sync COMC"}
    </button>{" "}
    {running && <button type="button" onClick={() => { stop.current = true; }}>Stop after current step</button>}
    {error && <p role="alert">{error}</p>}
    {progress && (running || previousRun || progress.phase !== "finished") && <div role="status">
      <p>{progress.phase === "finished" && incomplete ? "Sync finished with gaps" : labels[progress.phase]}.
        {progress.phase !== "finished" && !running ? " Progress saved." : ""}</p>
      <p>{progress.owned.toLocaleString()} owned copies · {progress.marketPages} listing pages · {
        progress.salesChecked.toLocaleString()} sales checks · {progress.salesPending.toLocaleString()} pending</p>
      <p>{progress.salesUnchanged.toLocaleString()} unchanged · {progress.salesEmpty.toLocaleString()} with no sales · {progress.salesAdded.toLocaleString()} new sale rows</p>
      {progress.unmatched > 0 && <p>{progress.unmatched.toLocaleString()} owned copies awaiting a catalogue match.</p>}
      {progress.unmatchedItems.length > 0 && <details>
        <summary>Unmatched Item IDs{progress.unmatched > progress.unmatchedItems.length ? " (first 20)" : ""}</summary>
        <p>{progress.unmatchedItems.join(", ")}</p>
      </details>}
      <p>Last saved progress {new Date(progress.updatedAt.replace(" ", "T") + "Z").toLocaleString()}.</p>
      {progress.marketBaseline && <p>This run established the Recently Added baseline.</p>}
      {progress.marketGap && <p>Could not reach the previous listing checkpoint. The previous verified checkpoint is still saved.</p>}
    </div>}
  </section>;
}
