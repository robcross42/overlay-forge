import { ComcSync } from "./ComcSync";
import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useMemo, useState } from "react";
import type { InventoryRefresh, InventoryTransport } from "../../modules/hockey-cards/src/ComcInventory";
import type { MarketTransport } from "../../modules/hockey-cards/src/ComcMarket";
import type { RecentSalesTransport, SalesTransport } from "../../modules/hockey-cards/src/ComcSalesHistory";
import type { CatalogIndexTransport } from "../../modules/hockey-cards/src/ComcCatalogIndex";
import { ComcWorkspace } from "../../modules/hockey-cards/src/ComcWorkspace";

type HockeyAvailability = { market: boolean; sales: boolean; inventoryRefresh: boolean; recentSales: boolean };

export function EmbeddedHockeyInventory({ sessionId }: { sessionId: string }) {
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
  return <>
    {available?.inventoryRefresh && available.sales && <ComcSync sessionId={sessionId}
      onProgress={status => { if (status.phase === "finished") setRevision(value => value + 1); }} />}
    <ComcWorkspace key={revision} inventory={load} refreshInventory={available?.inventoryRefresh ? refresh : undefined}
    market={available?.market ? market : undefined}
    sales={available?.sales ? sales : undefined}
    readRecentSales={available?.recentSales ? readRecentSales : undefined}
    catalogIndex={available?.sales ? catalogIndex : undefined} />
  </>;
}
