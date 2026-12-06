import { useEffect, useRef, useState } from "react";

type Progress = {
  scopes: number;
  completedScopes: number;
  verifiedPages: number;
  cards: number;
  pendingSales: number;
  completedSales: number;
  noSales: number;
};
type Step = {
  progress: Progress;
  pages: number;
  cardsAdded: number;
  salesChecked: number;
  salesAdded: number;
  interruption: string | null;
  more: boolean;
};
export type CatalogIndexTransport = {
  progress: () => Promise<Progress>;
  step: () => Promise<Step>;
};

function message(error: unknown) {
  return typeof error === "string" ? error
    : error instanceof Error ? error.message : "COMC indexing could not continue.";
}

export function ComcCatalogIndex({ transport }: { transport: CatalogIndexTransport }) {
  const [progress, setProgress] = useState<Progress>();
  const [running, setRunning] = useState(false);
  const [error, setError] = useState("");
  const [last, setLast] = useState<Step>();
  const stop = useRef(false);
  useEffect(() => {
    let active = true;
    void transport.progress().then(
      value => { if (active) setProgress(value); },
      cause => { if (active) setError(message(cause)); },
    );
    return () => { active = false; stop.current = true; };
  }, [transport]);

  async function run() {
    stop.current = false;
    setRunning(true);
    setError("");
    try {
      while (!stop.current) {
        const step = await transport.step();
        setLast(step);
        setProgress(step.progress);
        if (step.interruption) {
          setError(step.interruption);
          break;
        }
        if (!step.more) break;
      }
    } catch (cause) {
      setError(message(cause));
    } finally {
      setRunning(false);
    }
  }

  const done = progress && progress.completedScopes === progress.scopes
    && progress.pendingSales === 0;
  return <section aria-label="COMC card index">
    <h2>COMC card index</h2>
    <p>Read-only hockey indexing from your signed-in COMC window. Covers 2021–22 through 2025–26 Young Guns and their parallels, plus hockey rookies and serial-numbered cards in Topps Chrome, Panini Prizm, Bowman Chrome, and Donruss Optic. Uses Recent Sales, never paid History Points. Previously indexed cards from other sports remain saved but are paused.</p>
    <button type="button" disabled={running} onClick={() => void run()}>Start or resume indexing</button>{" "}
    {running && <button type="button" onClick={() => { stop.current = true; }}>Stop after current step</button>}
    {running && <p role="status">Reading COMC. Complete any security verification in the COMC window.</p>}
    {error && <p role="alert">{error}</p>}
    {progress && <div>
      <p>{progress.completedScopes} of {progress.scopes} hockey searches complete · {progress.verifiedPages} verified pages · {progress.cards} exact hockey cards indexed.</p>
      <p>{progress.completedSales} cards with Recent Sales · {progress.noSales} with no Recent Sales · {progress.pendingSales} awaiting sales read.</p>
      {done && <p role="status">The available COMC search pages and Recent Sales reads are complete for this index.</p>}
    </div>}
    {last && <p>Last step: {last.pages} pages, {last.cardsAdded} new cards, {last.salesChecked} sales pages checked, {last.salesAdded} new sale prices saved.</p>}
    <p>Each COMC catalogue ID and variant is separate. A search or sale page that cannot be verified remains incomplete.</p>
  </section>;
}
