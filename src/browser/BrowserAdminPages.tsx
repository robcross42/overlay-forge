import type { ChatgptStatus } from "./client";
import type { AdminTileStatus } from "../app/AdminHome";

export function browserChatgptTile(enabled: boolean, snapshot?: ChatgptStatus, error?: string): AdminTileStatus {
  if (!enabled) return { status: "Not connected", tone: "attention", detail: "Browser ChatGPT is unavailable." };
  if (error) return { status: "Problem", tone: "problem", detail: error };
  if (!snapshot) return { status: "Checking connection…", tone: "attention" };
  if (snapshot.state === "failed") return { status: "Problem", tone: "problem", detail: snapshot.detail };
  if (["connected", "requesting", "completed", "stopped", "stopping"].includes(snapshot.state)) {
    return { status: "Connected", tone: "connected", detail: snapshot.account || snapshot.detail };
  }
  const status = snapshot.state === "limited" ? "Limited access"
    : ["awaitingConsent", "authorizing"].includes(snapshot.state) ? "Signing in…" : "Not connected";
  return { status, tone: "attention", detail: snapshot.detail };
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
