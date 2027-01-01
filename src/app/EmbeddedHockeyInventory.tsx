import { ComcSync } from "./ComcSync";
import { HockeyBrowse } from "./HockeyBrowse";
import type { SearchResultTarget } from "./comcSearch";
import { nativeHockeyTransport, type HockeyTransport } from "./hockeyTransport";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ComcInventory, type InventoryRefresh, type InventoryTransport } from "../../modules/hockey-cards/src/ComcInventory";
import { ComcMarket, type MarketTransport } from "../../modules/hockey-cards/src/ComcMarket";
import { ComcSalesHistory, type RecentSalesTransport, type SalesTransport } from "../../modules/hockey-cards/src/ComcSalesHistory";
import { ComcCatalogIndex, type CatalogIndexTransport } from "../../modules/hockey-cards/src/ComcCatalogIndex";
import { PhysicalInventory, type PhysicalInventoryTransport } from "../../modules/hockey-cards/src/PhysicalInventory";
import type { ComcWorkspacePanels } from "./NativeComcWatch";
import "./hockey-workspace.css";

type HockeyAvailability = { market: boolean; sales: boolean; inventoryRefresh: boolean; recentSales: boolean; sync?: boolean; physicalPricing?: boolean };

const sections = [
  { id: "inventory", label: "Inventory" },
  { id: "physical", label: "Physical Inventory" },
  { id: "history", label: "My COMC History" },
  { id: "sales", label: "Sales Index" },
  { id: "browse", label: "Browse" },
  { id: "watchlist", label: "Watchlist" },
  { id: "scan", label: "Scan" },
  { id: "settings", label: "Settings" },
] as const;

type HockeySection = typeof sections[number]["id"];

export function EmbeddedHockeyInventory({ sessionId, panels, transport: browserTransport, observedCard }: {
  sessionId: string;
  panels: ComcWorkspacePanels;
  transport?: HockeyTransport;
  observedCard?: { url: string };
}) {
  const transport = useMemo(() => browserTransport ?? nativeHockeyTransport(sessionId), [browserTransport, sessionId]);
  const [section, setSection] = useState<HockeySection>("inventory");
  const [requestedCard, setRequestedCard] = useState(observedCard);
  const previousObservation = useRef(observedCard);
  const [requestedSearch, setRequestedSearch] = useState<SearchResultTarget>();
  const [requestedResults, setRequestedResults] = useState<SearchResultTarget>();
  const pane = useRef<HTMLDivElement>(null);
  const [scanNotice, setScanNotice] = useState("");
  const [revision, setRevision] = useState(0);
  const [available, setAvailable] = useState<HockeyAvailability>();
  const [availabilityError, setAvailabilityError] = useState("");
  useEffect(() => {
    let active = true;
    setAvailable(undefined);
    setAvailabilityError("");
    void transport.command<HockeyAvailability>("hockey_saved_availability")
      .then(result => { if (active) setAvailable(result); }, cause => {
        if (active) setAvailabilityError(typeof cause === "string" ? cause
          : cause instanceof Error ? cause.message : "Hockey Cards data is unavailable.");
      });
    return () => { active = false; };
  }, [transport]);
  const load = useCallback<InventoryTransport>(
    query => transport.command("hockey_inventory_query", { query }),
    [transport],
  );
  const market = useCallback<MarketTransport>(
    (sort, hideAt, hideAuctions, minAsking) => transport.command("hockey_saved_market", {
      query: { sort, hideAt, hideAuctions, minAsking },
    }),
    [transport],
  );
  const sales = useCallback<SalesTransport>(
    (card, allConditions) => transport.command("hockey_saved_sales", { query: { card, allConditions } }),
    [transport],
  );
  const physical = useMemo<PhysicalInventoryTransport>(() => ({
    request: request => transport.command("hockey_physical", { request }),
    startPrices: available?.physicalPricing ? () => transport.command("hockey_physical_prices_start") : undefined,
    priceStatus: () => transport.command("hockey_physical_prices_status"),
  }), [transport, available?.physicalPricing]);
  const refresh = useCallback<InventoryRefresh>(
    () => transport.command("hockey_inventory_refresh"),
    [transport],
  );
  const readRecentSales = useCallback<RecentSalesTransport>(
    sourceUrl => transport.command("hockey_read_recent_sales", { sourceUrl }),
    [transport],
  );
  const catalogIndex = useMemo<CatalogIndexTransport>(() => ({
    progress: () => transport.command("hockey_catalog_index_progress"),
    step: skipCardIds => transport.command("hockey_catalog_index_step", { skipCardIds }),
  }), [transport]);
  useEffect(() => {
    if (observedCard && observedCard !== previousObservation.current && available?.sales) {
      previousObservation.current = observedCard;
      setRequestedCard(observedCard);
      setSection("sales");
    }
  }, [observedCard, available?.sales]);
  useEffect(() => {
    pane.current?.scrollTo(0, 0);
  }, [section, requestedCard]);

  function viewSales(url: string) {
    setRequestedCard({ url });
    setSection("sales");
  }

  function scanSearch(target: SearchResultTarget) {
    setRequestedSearch({ ...target });
    setSection("scan");
  }

  function viewResults(target: SearchResultTarget) {
    setRequestedResults({ ...target });
    setSection("browse");
  }

  return <div className="hockey-workspace" onClickCapture={event => {
    // Explicit session controls own their actions, including reset and forget.
    if (event.target instanceof Element && event.target.closest("button") && !event.target.closest("#hockey-settings, [data-hockey-physical], [data-hockey-local]")) {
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
        data-hockey-physical={id === "physical" ? "" : undefined}
        data-hockey-local={id === "watchlist" ? "" : undefined}
        onClick={() => setSection(id)}>{label}</button>)}
    </nav>
    <div className="hockey-pane comc-inventory" ref={pane}>
      {availabilityError && <p role="alert">{availabilityError}</p>}
      {scanNotice && section !== "scan" && section !== "watchlist" && <p role="status">{scanNotice}</p>}
      {panels.verification}
      {section !== "settings" && panels.connectionNotice}
      <div id="hockey-inventory" hidden={section !== "inventory"}>
        <ComcInventory key={revision} load={load} refresh={available?.inventoryRefresh ? refresh : undefined} />
      </div>
      <section id="hockey-physical" hidden={section !== "physical"} data-hockey-physical aria-label="Physical Inventory">
        {section === "physical" && (available?.sales ? <PhysicalInventory transport={physical} />
          : available && <p>The saved hockey catalogue is unavailable.</p>)}
      </section>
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
        {available?.sales && !browserTransport && <details className="hockey-research-tools">
          <summary>Catalogue index tools</summary>
          <ComcCatalogIndex transport={catalogIndex} />
        </details>}
        {available && !available.sales && !available.market && <p>Saved sales and listings are unavailable.</p>}
      </section>
      <section id="hockey-browse" hidden={section !== "browse"} aria-label="Browse">
        {available?.sales && <HockeyBrowse key={sessionId} transport={transport} visible={section === "browse"} revision={revision}
          requestedResults={requestedResults} onScan={scanSearch} onViewSales={viewSales} />}
        {available && !available.sales && <p>The saved catalogue is unavailable.</p>}
      </section>
      <section hidden={section !== "scan" && section !== "watchlist"} aria-label="COMC scanner">
        {(available?.sync ?? available?.inventoryRefresh) && available?.sales ? <ComcSync key={sessionId} watchlist={section === "watchlist"} onViewSales={viewSales} transport={transport} revision={revision} requestedSearch={requestedSearch} onViewResults={viewResults}
          onNotice={setScanNotice} onProgress={status => { if (status.phase === "finished") setRevision(value => value + 1); }} />
          : available && <p>COMC sync is unavailable.</p>}
      </section>
      <div id="hockey-settings" hidden={section !== "settings"}>{panels.settings}</div>
    </div>
  </div>;
}
