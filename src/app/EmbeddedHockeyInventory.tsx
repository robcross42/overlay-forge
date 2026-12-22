import { ComcSync } from "./ComcSync";
import { HockeyBrowse } from "./HockeyBrowse";
import type { SearchCriteria } from "./comcSearch";
import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ComcInventory, type InventoryRefresh, type InventoryTransport } from "../../modules/hockey-cards/src/ComcInventory";
import { ComcMarket, type MarketTransport } from "../../modules/hockey-cards/src/ComcMarket";
import { ComcSalesHistory, type RecentSalesTransport, type SalesTransport } from "../../modules/hockey-cards/src/ComcSalesHistory";
import { ComcCatalogIndex, type CatalogIndexTransport } from "../../modules/hockey-cards/src/ComcCatalogIndex";
import type { ComcWorkspacePanels } from "./NativeComcWatch";
import "./hockey-workspace.css";

type HockeyAvailability = { market: boolean; sales: boolean; inventoryRefresh: boolean; recentSales: boolean };

const sections = [
  { id: "inventory", label: "Inventory" },
  { id: "history", label: "My COMC History" },
  { id: "sales", label: "Sales Index" },
  { id: "browse", label: "Browse" },
  { id: "scan", label: "Scan" },
  { id: "settings", label: "Settings" },
] as const;

type HockeySection = typeof sections[number]["id"];

export function EmbeddedHockeyInventory({ sessionId, panels }: {
  sessionId: string;
  panels: ComcWorkspacePanels;
}) {
  const [section, setSection] = useState<HockeySection>("inventory");
  const [requestedCard, setRequestedCard] = useState<{ url: string }>();
  const [requestedCriteria, setRequestedCriteria] = useState<SearchCriteria>();
  const [requestedResults, setRequestedResults] = useState<{ criteria: SearchCriteria }>();
  const pane = useRef<HTMLDivElement>(null);
  const [revision, setRevision] = useState(0);
  const [available, setAvailable] = useState<HockeyAvailability>();
  useEffect(() => {
    let active = true;
    void invoke<HockeyAvailability>("hockey_saved_availability", { sessionId })
      .then(result => { if (active) setAvailable(result); }, () => undefined);
    return () => { active = false; };
  }, [sessionId]);
  const load = useCallback<InventoryTransport>(
    query => invoke("hockey_inventory_query", { sessionId, query }),
    [sessionId],
  );
  const market = useCallback<MarketTransport>(
    (sort, hideAt, hideAuctions, minAsking) => invoke("hockey_saved_market", {
      sessionId, query: { sort, hideAt, hideAuctions, minAsking },
    }),
    [sessionId],
  );
  const sales = useCallback<SalesTransport>(
    card => invoke("hockey_saved_sales", { sessionId, query: { card } }),
    [sessionId],
  );
  const refresh = useCallback<InventoryRefresh>(
    () => invoke("hockey_inventory_refresh", { sessionId }),
    [sessionId],
  );
  const readRecentSales = useCallback<RecentSalesTransport>(
    sourceUrl => invoke("hockey_read_recent_sales", { sessionId, sourceUrl }),
    [sessionId],
  );
  const catalogIndex = useMemo<CatalogIndexTransport>(() => ({
    progress: () => invoke("hockey_catalog_index_progress", { sessionId }),
    step: skipCardIds => invoke("hockey_catalog_index_step", { sessionId, skipCardIds }),
  }), [sessionId]);
  useEffect(() => {
    pane.current?.scrollTo(0, 0);
  }, [section, requestedCard]);

  function viewSales(url: string) {
    setRequestedCard({ url });
    setSection("sales");
  }

  function scanCriteria(criteria: SearchCriteria) {
    setRequestedCriteria({ ...criteria });
    setSection("scan");
  }

  function viewResults(criteria: SearchCriteria) {
    setRequestedResults({ criteria: { ...criteria } });
    setSection("browse");
  }

  return <div className="hockey-workspace" onClickCapture={event => {
    // Explicit session controls own their actions, including reset and forget.
    if (event.target instanceof Element && event.target.closest("button") && !event.target.closest("#hockey-settings")) {
      panels.ensureConnected();
    }
  }}>
    <nav className="hockey-section-nav" aria-label="Hockey Cards sections">
      <p className="hockey-connection" data-connected={panels.connected} role="status">
        <span className="status-dot" aria-hidden="true" />
        {panels.connected ? "Connected" : panels.connecting ? "Connecting…" : "Disconnected"}
      </p>
      {sections.map(({ id, label }) => <button key={id} type="button"
        aria-current={section === id ? "page" : undefined}
        aria-controls={`hockey-${id}`}
        onClick={() => setSection(id)}>{label}</button>)}
    </nav>
    <div className="hockey-pane comc-inventory" ref={pane}>
      {panels.verification}
      {section !== "settings" && panels.connectionNotice}
      <div id="hockey-inventory" hidden={section !== "inventory"}>
        <ComcInventory key={revision} load={load} refresh={available?.inventoryRefresh ? refresh : undefined} />
      </div>
      <section id="hockey-history" hidden={section !== "history"} aria-labelledby="hockey-history-title">
        <h2 id="hockey-history-title">My COMC History</h2>
        <p>Overlay Forge doesn’t yet import your COMC purchases, sales, or account balance.</p>
      </section>
      <section id="hockey-sales" hidden={section !== "sales"} aria-labelledby="hockey-sales-title">
        <h2 id="hockey-sales-title">Sales Index</h2>
        {available?.sales && <ComcSalesHistory key={revision}
          sales={sales} readRecentSales={available.recentSales ? readRecentSales : undefined}
          requestedCard={requestedCard} visible={section === "sales"} />}
        {available?.market && <details className="hockey-research-tools">
          <summary>Saved listings and filters</summary>
          <ComcMarket key={revision} market={market} onViewSales={available.sales ? url => setRequestedCard({ url }) : undefined} />
        </details>}
        {available?.sales && <details className="hockey-research-tools">
          <summary>Catalogue index tools</summary>
          <ComcCatalogIndex transport={catalogIndex} />
        </details>}
        {available && !available.sales && !available.market && <p>Saved sales and listings are unavailable.</p>}
      </section>
      <section id="hockey-browse" hidden={section !== "browse"} aria-label="Browse">
        {available?.sales && <HockeyBrowse key={sessionId} sessionId={sessionId} visible={section === "browse"} revision={revision}
          requestedResults={requestedResults} onScan={scanCriteria} onViewSales={viewSales} />}
        {available && !available.sales && <p>The saved catalogue is unavailable.</p>}
      </section>
      <section id="hockey-scan" hidden={section !== "scan"} aria-label="Scan">
        {available?.inventoryRefresh && available.sales ? <ComcSync sessionId={sessionId} revision={revision} requestedCriteria={requestedCriteria} onViewResults={viewResults}
          onProgress={status => { if (status.phase === "finished") setRevision(value => value + 1); }} />
          : available && <p>COMC sync is unavailable.</p>}
        <div className="hockey-hourly">
          <button type="button" disabled>Enable hourly watch</button>
          <p className="muted">Hourly watch is disabled.</p>
        </div>
      </section>
      <div id="hockey-settings" hidden={section !== "settings"}>{panels.settings}</div>
    </div>
  </div>;
}
