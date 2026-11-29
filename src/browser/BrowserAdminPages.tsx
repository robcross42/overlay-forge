import type { ChatgptStatus } from "./client";
import { ConnectionTiles, unconnectedAccountTiles, type ConnectionTile } from "../app/ConnectionTiles";

export type Integration = ConnectionTile;

export function browserChatgptTile(enabled: boolean, snapshot?: ChatgptStatus, error?: string): Integration {
  const base = { key: "chatgpt", name: "ChatGPT", symbol: "✳" };
  if (!enabled) return { ...base, status: "Not connected", tone: "attention", detail: "Browser ChatGPT is unavailable." };
  if (error) return { ...base, status: "Problem", tone: "problem", detail: error };
  if (!snapshot) return { ...base, status: "Checking connection…", tone: "attention" };
  if (snapshot.state === "failed") return { ...base, status: "Problem", tone: "problem", detail: snapshot.detail };
  if (["connected", "requesting", "completed", "stopped", "stopping"].includes(snapshot.state)) {
    return { ...base, status: "Connected", tone: "connected", detail: snapshot.account || snapshot.detail };
  }
  const status = snapshot.state === "limited" ? "Limited access"
    : ["awaitingConsent", "authorizing"].includes(snapshot.state) ? "Signing in…" : "Not connected";
  return { ...base, status, tone: "attention", detail: snapshot.detail };
}

export const browserUnconnectedAccounts: Integration[] = unconnectedAccountTiles.map((tile) => ({
  ...tile, status: "Not connected", tone: "attention",
}));

export function BrowserAdminHome({ integrations, refresh }: { integrations: Integration[]; refresh: () => void }) {
  return <section className="panel browser-admin-home">
    <header className="row">
      <h1>Home</h1>
      <button type="button" onClick={refresh}>Refresh status</button>
    </header>
    <h2>Integrations</h2>
    <ConnectionTiles tiles={integrations} label="Integrations" />
  </section>;
}

export function BrowserMonitoring({ chatgpt, error, refresh }: {
  chatgpt?: ChatgptStatus; error: string; refresh: () => void;
}) {
  return <section className="panel">
    <header className="row">
      <h1>Monitoring</h1>
      <button type="button" onClick={refresh}>Refresh status</button>
    </header>
    <article className="account">
      <strong>ChatGPT</strong>
      <p role="status">{chatgpt?.detail ?? "No ChatGPT activity is available."}</p>
      {chatgpt?.observedAt && <p>
        Last recorded update: <time dateTime={new Date(chatgpt.observedAt * 1000).toISOString()}>
          {new Date(chatgpt.observedAt * 1000).toLocaleString()}
        </time>
      </p>}
    </article>
    {error && <p className="error" role="alert">{error}</p>}
  </section>;
}
