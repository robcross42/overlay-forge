import type { ChatgptConnection } from "../ai/hub";
import type { GoogleSession } from "./GoogleSession";
import { ConnectionTiles, unconnectedAccountTiles, type ConnectionTile } from "./ConnectionTiles";

class ConnectionStatus {
  static chatgpt(connection?: ChatgptConnection | null): ConnectionTile {
    const base = { key: "chatgpt", name: "ChatGPT", symbol: "✳" };
    if (!connection) return { ...base, status: "Unavailable", tone: "inactive" };
    const connected = ["connected", "verified"].includes(connection.state);
    const attention = ["limited", "failed", "unknown", "authorizing", "verifying", "stopping"].includes(connection.state);
    return { ...base, status: connection.state === "verified" ? "Connected" : connection.state.charAt(0).toUpperCase() + connection.state.slice(1),
      tone: connected ? "connected" : attention ? "attention" : "inactive", detail: connection.accountLabel ?? undefined };
  }
  static all(session: GoogleSession, connection?: ChatgptConnection | null): ConnectionTile[] {
    return [
      { key: "google", name: "Google", symbol: "G", status: "Signed in", tone: "connected", detail: session.profile?.email ?? undefined },
      this.chatgpt(connection),
      ...unconnectedAccountTiles.map((tile): ConnectionTile => ({
        ...tile, status: tile.key === "codex" || tile.key === "dot" ? "Unavailable" : "Not connected", tone: "inactive",
      })),
    ];
  }
}

export function ConnectionDashboard({ session, connection, onAccounts }: {
  session: GoogleSession; connection?: ChatgptConnection | null; onAccounts: () => void;
}) {
  return <ConnectionTiles tiles={ConnectionStatus.all(session, connection).map(tile => ({ ...tile, open: onAccounts }))} />;
}
