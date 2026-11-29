import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
export function ImportBuyNow({
  account,
  onClose,
  onImported,
}: {
  account: string;
  onClose: () => void;
  onImported: (result: { updated: number; skipped: number }) => void;
}) {
  const [text, setText] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const submit = async () => {
    setBusy(true);
    setError("");
    try {
      onImported(
        await invoke<{ updated: number; skipped: number }>(
          "market_import_saved",
          { account, text },
        ),
      );
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <div className="modal-backdrop">
      <section
        className="modal"
        role="dialog"
        aria-modal="true"
        aria-label="Import saved Buy It Now listings"
        onKeyDown={(e) => {
          if (e.key === "Escape" && !busy) onClose();
        }}
      >
        <h2>Refresh from saved listings</h2>
        <p>
          Live refresh needs approved eBay API access. Import Buy It Now
          listings you captured yourself.
        </p>
        <label>
          Saved listings CSV
          <input
            autoFocus
            type="file"
            accept=".csv,text/csv"
            disabled={busy}
            onChange={(e) => {
              const file = e.target.files?.[0];
              if (!file) return;
              if (file.size > 2 * 1024 * 1024) {
                setError("File exceeds 2 MB.");
                return;
              }
              void file
                .text()
                .then(setText)
                .catch(() => setError("Could not read file."));
            }}
          />
        </label>
        <label>
          Or paste CSV
          <textarea
            rows={8}
            value={text}
            disabled={busy}
            onChange={(e) => setText(e.target.value)}
            placeholder="query,title,price,currency,shipping,url,captured_on,buying_format"
          />
        </label>
        <details>
          <summary>CSV format</summary>
          <p>
            Use a complete search phrase from Download search list for query.
            Price and shipping are decimals in USD or CAD; leave unknown
            shipping empty. captured_on is the original YYYY-MM-DD capture date.
            buying_format must be buy_it_now. Quote fields containing commas.
          </p>
          <code>
            query,title,price,currency,shipping,url,captured_on,buying_format
          </code>
          <p>This imports supplied listings only; it does not contact eBay.</p>
        </details>
        {error && (
          <p role="alert" className="error">
            {error}
          </p>
        )}
        <div className="actions">
          <button disabled={busy || !text.trim()} onClick={() => void submit()}>
            {busy ? "Importing…" : "Import saved prices"}
          </button>
          <button disabled={busy} onClick={onClose}>
            Cancel
          </button>
        </div>
      </section>
    </div>
  );
}
