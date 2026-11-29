export interface ConnectionTile {
  key: string;
  name: string;
  symbol: string;
  status: string;
  tone: "connected" | "attention" | "problem" | "inactive";
  detail?: string;
  open?: () => void;
}

export const unconnectedAccountTiles = [
  { key: "gmail", name: "Gmail", symbol: "✉" },
  { key: "calendar", name: "Calendar", symbol: "▦" },
  { key: "codex", name: "Codex", symbol: "⌘" },
  { key: "dot", name: "Dot", symbol: "●" },
] as const;

export function ConnectionTiles({ tiles, label = "Connections" }: {
  tiles: ConnectionTile[];
  label?: string;
}) {
  return <div className="connection-dashboard" role="list" aria-label={label}>
    {tiles.map(({ key, name, symbol, status, tone, detail, open }) => {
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
  </div>;
}
