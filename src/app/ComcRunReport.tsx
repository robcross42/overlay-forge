import { useState } from "react";
import { observedTime } from "./comcSearch";

export type SalesScope = "regular" | "marketOnly" | "fullCatalogue" | "watchlist" | "discovery";

const scopeNames = {
  regular: "Regular", marketOnly: "Market only", fullCatalogue: "Full catalogue",
  watchlist: "Watchlist", discovery: "Discovery",
};

const reasons = {
  user: "Paused by owner", authentication: "Sign-in needed", verification: "Verification needed",
  rateLimit: "Rate limited", missingData: "Missing data", transient: "Temporary failure", fatal: "Failed",
};

export type RunSummary = {
  runId: number;
  state: "idle" | "queued" | "running" | "paused" | "completed" | "failed" | "cancelled";
  category: keyof typeof reasons | null;
  lastSuccessAt: string | null;
  retries: number;
  blocked: number;
  durationSeconds: number;
  modelInvocations: number;
  events: { at: string; kind: string; phase: string; checked: number }[];
};

export function CopyReport({ label, text, disabled }: { label: string; text: string; disabled?: boolean }) {
  const [copied, setCopied] = useState(false);
  const [manual, setManual] = useState("");
  async function copy() {
    try {
      await navigator.clipboard.writeText(text);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 2000);
    } catch {
      setManual(text);
    }
  }
  return <>
    <button type="button" disabled={disabled} onClick={() => void copy()}>{copied ? "Copied" : label}</button>
    {manual && <label>Copy manually
      <textarea readOnly value={manual} onFocus={event => event.currentTarget.select()} />
      <button type="button" onClick={() => setManual("")}>Close</button>
    </label>}
  </>;
}

export function ComcRunReport({ summary, progress }: {
  summary: RunSummary;
  progress: { salesScope: SalesScope; phase: string; salesChecked: number; salesPending: number; marketPages: number; startedAt: string };
}) {
  const title = [
    `Scan #${summary.runId}`, scopeNames[progress.salesScope], summary.state,
    summary.category && reasons[summary.category],
  ].filter(Boolean).join(" · ");
  const counts = `${progress.marketPages} pages · ${progress.salesChecked} sales checks · ${progress.salesPending} pending`;
  const metrics = `${summary.durationSeconds}s · ${summary.retries} retries · ${summary.blocked} blocked · ${summary.modelInvocations} model calls`;
  const events = summary.events.map(event => `${event.at} UTC · ${event.kind} · ${event.phase} · ${event.checked} checked`);
  const report = [title, `${progress.startedAt} UTC · ${progress.phase}`, counts, metrics, ...events].join("\n");
  if (summary.state === "idle") return <p className="muted">No scans yet.</p>;
  return <div data-hockey-local className="hockey-run-report">
    <strong>{title}</strong>
    <span>{counts}</span>
    <small>Last successful sync {summary.lastSuccessAt ? observedTime(summary.lastSuccessAt).toLocaleString() : "unavailable"}</small>
    <details>
      <summary>Run report · {metrics}</summary>
      {events.map((line, index) => <small key={index}>{line}</small>)}
      <CopyReport label="Copy diagnostic summary" text={report} />
      <small>For a one-time review, ask Codex to diagnose this scan ID and failure using only the copied report.</small>
    </details>
  </div>;
}
