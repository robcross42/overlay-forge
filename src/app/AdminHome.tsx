const integrations = [
  { key: "google", name: "Google", symbol: "G" },
  { key: "chatgpt", name: "ChatGPT", symbol: "✳" },
  { key: "gmail", name: "Gmail", symbol: "✉" },
  { key: "calendar", name: "Calendar", symbol: "▦" },
  { key: "codex", name: "Codex", symbol: "⌘" },
  { key: "dot", name: "Dot", symbol: "●" },
  { key: "media", name: "Media", symbol: "▸" },
  { key: "projects", name: "Projects", symbol: "▤" },
  { key: "github", name: "GitHub", symbol: "◈" },
  { key: "hockey", name: "Hockey Cards", symbol: "▣" },
  { key: "comc", name: "COMC", symbol: "C" },
  { key: "local-llm", name: "Local LLM Chat", symbol: "◇" },
] as const;

export type AdminTileKey = typeof integrations[number]["key"];
export interface AdminTileStatus {
  status: string;
  tone: "connected" | "attention" | "problem" | "inactive";
  detail?: string;
  open?: () => void;
}
export type AdminTiles = Partial<Record<AdminTileKey, AdminTileStatus>>;

const disconnected: AdminTileStatus = { status: "Not connected", tone: "attention" };

export function AdminHome({ tiles, refresh }: { tiles: AdminTiles; refresh: () => void }) {
  return <section className="panel admin-home">
    <header className="row">
      <h1>Home</h1>
      <button type="button" onClick={refresh}>Refresh status</button>
    </header>
    <h2>Integrations</h2>
    <div className="connection-dashboard" role="list" aria-label="Integrations">
      {integrations.map(({ key, name, symbol }) => {
        const { status, tone, detail, open } = tiles[key] ?? disconnected;
        const className = `connection-tile connection-${tone}`;
        const content = <>
          <span className="connection-symbol" aria-hidden="true">{symbol}</span>
          <strong>{name}</strong>
          <span className="connection-status"><span className="status-dot" aria-hidden="true" />{status}</span>
          {detail && <small>{detail}</small>}
        </>;
        return <div role="listitem" key={key}>
          {open ? <button type="button" className={className} onClick={open} aria-label={`${name}: ${status}`}>
            {content}
          </button> : <div className={className}>{content}</div>}
        </div>;
      })}
    </div>
  </section>;
}
