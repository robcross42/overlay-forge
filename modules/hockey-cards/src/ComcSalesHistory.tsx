import { useEffect, useState } from "react";
import { ComcCaptureInput } from "./ComcCaptureInput";
import { readSalesCapture, type SalesObservation } from "./comcCapture";
import "./comc-inventory.css";

export type SaleRow = {
  soldOn: string;
  priceCents: number;
  currency: string;
  itemUid: string | null;
  gradeNotes?: string | null;
};
type CardReference = { catalogId: string; sourceUrl: string | null };
export type SalesPage = {
  cards: CardReference[];
  selected: CardReference | null;
  sales: SaleRow[];
  savedCards: number;
  savedSales: number;
};
export type SalesTransport = (card: string | null, allConditions?: boolean) => Promise<SalesPage>;
export type RecentSalesTransport = (
  sourceUrl: string,
) => Promise<{ read: number; pages: number; added: number }>;

export type SalesCaptureTransport = (
  observation: SalesObservation,
) => Promise<{ added: number }>;

export function ComcSalesHistory({
  sales,
  importSales,
  readRecentSales,
  requestedCard,
  visible,
}: {
  sales: SalesTransport;
  importSales?: SalesCaptureTransport;
  readRecentSales?: RecentSalesTransport;
  requestedCard?: { url: string };
  visible: boolean;
}) {
  const [history, setHistory] = useState<SalesPage>();
  const [summary, setSummary] = useState<{ savedCards: number; savedSales: number }>();
  const [summaryError, setSummaryError] = useState("");
  const [salesError, setSalesError] = useState("");
  const [cardInput, setCardInput] = useState("");
  const [allConditions, setAllConditions] = useState(false);
  const [reading, setReading] = useState(false);
  const [readStatus, setReadStatus] = useState("");
  const [readError, setReadError] = useState("");
  const [selection, setSelection] = useState<{ card: string | null }>({
    card: null,
  });

  useEffect(() => {
    if (!visible) return;
    let active = true;
    let timer: number | undefined;
    setHistory(undefined);
    setSalesError("");

    function updateSummary(result: SalesPage) {
      setSummary(previous =>
        previous?.savedCards === result.savedCards && previous.savedSales === result.savedSales
          ? previous : { savedCards: result.savedCards, savedSales: result.savedSales });
      setSummaryError("");
    }

    async function refreshSummary() {
      try {
        const result = await sales(null);
        if (active) updateSummary(result);
      } catch {
        if (active) setSummaryError("Saved sales total could not refresh.");
      } finally {
        if (active) timer = window.setTimeout(refreshSummary, 5_000);
      }
    }

    async function loadSelection() {
      try {
        const result = await sales(selection.card, allConditions);
        if (!active) return;
        setHistory(result);
        updateSummary(result);
      } catch (error) {
        if (active) setSalesError(typeof error === "string" ? error
          : error instanceof Error ? error.message : "Could not load sales history.");
      } finally {
        if (active) timer = window.setTimeout(refreshSummary, 5_000);
      }
    }

    void loadSelection();
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [selection, sales, visible, allConditions]);

  useEffect(() => {
    if (!requestedCard) return;
    setCardInput(requestedCard.url);
    setAllConditions(false);
    setSelection({ card: requestedCard.url });
  }, [requestedCard]);

  function showHistory(card: string) {
    setCardInput(card);
    setSelection({ card });
  }

  async function readCard() {
    if (!readRecentSales || reading) return;
    const card = cardInput.trim();
    setReading(true);
    setReadError("");
    setReadStatus("Reading COMC Recent Sales…");
    try {
      const result = await readRecentSales(card);
      showHistory(card);
      setReadStatus(result.read
        ? `Read ${result.read} sales across ${result.pages} page(s). Saved ${result.added} new sales.`
        : "COMC displayed no Recent Sales for this card.");
    } catch (error) {
      setReadStatus("");
      setReadError(typeof error === "string" ? error :
        error instanceof Error ? error.message : "Could not read COMC Recent Sales.");
    } finally {
      setReading(false);
    }
  }

  return (
    <section className="panel" aria-label="Saved COMC sales history">
      <h2>Saved sales history</h2>
      {summary && <p role="status">
        Database total · {summary.savedSales.toLocaleString("en-US")} saved sale rows · {summary.savedCards.toLocaleString("en-US")} catalogue cards.
      </p>}
      {summaryError && <p role="alert">{summaryError}</p>}
      <form
        onSubmit={(event) => {
          event.preventDefault();
          setSelection({ card: cardInput.trim() || null });
        }}
      >
        <label>
          Market card URL or catalog ID
          <input
            maxLength={2048}
            value={cardInput}
            onChange={(event) => setCardInput(event.target.value)}
          />
        </label>
        <button type="submit">Load saved sales</button>
        {selection.card && <button type="button" onClick={() => {
          setCardInput("");
          setSelection({ card: null });
        }}>Show totals</button>}
        {readRecentSales && (
          <button type="button" disabled={reading || !cardInput.trim()}
            onClick={() => void readCard()}>
            Read Recent Sales
          </button>
        )}
      </form>
      {readStatus && <p role="status">{readStatus}</p>}
      {readError && <p role="alert">{readError}</p>}
      {importSales && (
        <div>
          <p>
            Recent Sales can sync from Brave. You can also import a sanitized
            HAR.
          </p>
          <ComcCaptureInput
            label="Import sales HAR"
            importFile={async (file) => {
              const observations = await readSalesCapture(file);
              let added = 0;
              for (const observation of observations) {
                added += (await importSales(observation)).added;
              }
              const last = observations[observations.length - 1];
              if (last) showHistory(last.sourceUrl);
              return added
                ? `${added} new sale(s) saved.`
                : "These sales are already saved.";
            }}
          />
        </div>
      )}
      {history && history.cards.length > 0 && (
        <label>
          Recently sold cards (up to 50 shown)
          <select
            value={
              history.cards.some(
                (saved) => saved.catalogId === history.selected?.catalogId,
              )
                ? (history.selected?.catalogId ?? "")
                : ""
            }
            onChange={(event) => {
              if (event.target.value) showHistory(event.target.value);
            }}
          >
            <option value="">Choose a saved card</option>
            {history.cards.map((saved) => {
              const player = saved.sourceUrl?.split("/")[8]?.replace(/_/g, " ");
              return (
                <option key={saved.catalogId} value={saved.catalogId}>
                  {player
                    ? `${player} · ${saved.catalogId}`
                    : `Catalog ${saved.catalogId}`}
                </option>
              );
            })}
          </select>
        </label>
      )}
      {history?.selected && <label className="hockey-checkbox">
        <input type="checkbox" checked={allConditions} onChange={event => setAllConditions(event.target.checked)} />
        Include graded, marked-condition and unverified sales
      </label>}
      {salesError && <p role="alert">{salesError}</p>}
      {!history && !salesError && <p role="status">Loading saved sales…</p>}
      {history?.selected && (
        <p>
          Catalog ID {history.selected.catalogId} · {allConditions ? "All saved sales" : "Verified unmarked raw sales"}
          {history.selected.sourceUrl && (
            <>
              {" "}
              ·{" "}
              <a
                href={history.selected.sourceUrl}
                target="_blank"
                rel="noreferrer"
              >
                Open on COMC
              </a>
            </>
          )}
        </p>
      )}
      {history && !history.selected && history.savedCards > 0 && (
        <p>Select a card to view its sale dates and prices.</p>
      )}
      {history && history.sales.length === 0 && (history.selected || history.savedCards === 0) && (
        <p role="status">
          {history.selected
            ? `No ${allConditions ? "saved" : "verified unmarked raw"} sales for catalog ID ${history.selected.catalogId}.`
            : "No COMC sales have been saved yet."}
        </p>
      )}
      {history && history.sales.length > 0 && (
        <>
          <p role="status">{history.sales.length} saved sale(s).</p>
          <div
            className="comc-inventory-table"
            tabIndex={0}
            aria-label="Completed sales"
          >
            <table>
              <thead>
                <tr>
                  <th scope="col">Sale date</th>
                  <th scope="col">Sale price</th>
                  {allConditions && <th scope="col">Grade &amp; Notes</th>}
                  <th scope="col">Item UID</th>
                </tr>
              </thead>
              <tbody>
                {history.sales.map((sale, index) => (
                  <tr key={index}>
                    <td>{sale.soldOn}</td>
                    <td>
                      {new Intl.NumberFormat("en-US", {
                        style: "currency",
                        currency: sale.currency,
                        currencyDisplay: "code",
                      }).format(sale.priceCents / 100)}
                    </td>
                    {allConditions && <td>{sale.gradeNotes == null ? "Condition unverified" : sale.gradeNotes || "Unmarked"}</td>}
                    <td>{sale.itemUid ?? "Unknown"}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </>
      )}
    </section>
  );
}
