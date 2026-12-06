import { useEffect, useRef, useState } from "react";
import {
  ComcInventory,
  type InventoryCaptureTransport,
  type InventoryRefresh,
  type InventoryTransport,
} from "./ComcInventory";
import {
  ComcMarket,
  type MarketRefresh,
  type MarketTransport,
} from "./ComcMarket";
import {
  ComcSalesHistory,
  type RecentSalesTransport,
  type SalesCaptureTransport,
  type SalesTransport,
} from "./ComcSalesHistory";
import { ComcResearchScanner, type ResearchTransport } from "./ComcResearchScanner";
import { ComcCatalogIndex, type CatalogIndexTransport } from "./ComcCatalogIndex";
import "./comc-inventory.css";

type Section = "inventory" | "market" | "history" | "research" | "index";
type CardRequest = { url: string };

export function ComcWorkspace({
  inventory,
  market,
  refreshMarket,
  sales,
  importInventory,
  refreshInventory,
  importSales,
  readRecentSales,
  observedCard,
  research,
  catalogIndex,
}: {
  inventory: InventoryTransport;
  market?: MarketTransport;
  refreshMarket?: MarketRefresh;
  sales?: SalesTransport;
  importInventory?: InventoryCaptureTransport;
  refreshInventory?: InventoryRefresh;
  importSales?: SalesCaptureTransport;
  readRecentSales?: RecentSalesTransport;
  observedCard?: CardRequest;
  research?: ResearchTransport;
  catalogIndex?: CatalogIndexTransport;
}) {
  const [section, setSection] = useState<Section>("inventory");
  const [requestedCard, setRequestedCard] = useState(observedCard);
  const previousObservation = useRef(observedCard);
  const content = useRef<HTMLDivElement>(null);
  const sections: { id: Section; label: string }[] = [
    { id: "inventory", label: "Inventory" },
  ];
  if (market || sales) sections.push({ id: "market", label: "Market" });
  if (sales) sections.push({ id: "history", label: "Sales History" });
  if (research) sections.push({ id: "research", label: "Research Scanner" });
  if (catalogIndex) sections.push({ id: "index", label: "COMC Card Index" });
  const active = sections.some(({ id }) => id === section)
    ? section
    : "inventory";

  useEffect(() => {
    if (observedCard && observedCard !== previousObservation.current && sales) {
      setRequestedCard(observedCard);
      setSection("history");
    }
    previousObservation.current = observedCard;
  }, [observedCard, sales]);

  useEffect(() => {
    content.current?.scrollTo(0, 0);
  }, [active, requestedCard]);

  function openHistory(url: string) {
    setRequestedCard({ url });
    setSection("history");
  }

  return (
    <section className="comc-workspace" aria-label="Hockey Cards workspace">
      <nav className="comc-workspace-tabs" aria-label="Hockey Cards sections">
        {sections.map(({ id, label }) => (
          <button
            key={id}
            type="button"
            aria-pressed={active === id}
            onClick={() => setSection(id)}
          >
            {label}
          </button>
        ))}
      </nav>
      <div className="comc-workspace-content comc-inventory" ref={content}>
        <div hidden={active !== "inventory"}>
          <ComcInventory load={inventory} importCapture={importInventory} refresh={refreshInventory} />
        </div>
        {(market || sales) && (
          <div hidden={active !== "market"}>
            <ComcMarket
              market={market}
              refreshMarket={refreshMarket}
              onViewSales={sales ? openHistory : undefined}
            />
          </div>
        )}
        {research && (
          <div hidden={active !== "research"}>
            <ComcResearchScanner transport={research} savedAvailable={Boolean(market)} />
          </div>
        )}
        {catalogIndex && (
          <div hidden={active !== "index"}>
            <ComcCatalogIndex transport={catalogIndex} />
          </div>
        )}
        {sales && (
          <div hidden={active !== "history"}>
            <ComcSalesHistory
              sales={sales}
              importSales={importSales}
              readRecentSales={readRecentSales}
              requestedCard={requestedCard}
              visible={active === "history"}
            />
          </div>
        )}
      </div>
    </section>
  );
}
