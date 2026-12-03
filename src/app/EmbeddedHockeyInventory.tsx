import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useState } from "react";
import type { InventoryTransport } from "../../modules/hockey-cards/src/ComcInventory";
import type { MarketTransport } from "../../modules/hockey-cards/src/ComcMarket";
import type { SalesTransport } from "../../modules/hockey-cards/src/ComcSalesHistory";
import type { PhysicalTransport } from "../../modules/hockey-cards/src/PhysicalInventory";
import { ComcWorkspace } from "../../modules/hockey-cards/src/ComcWorkspace";

export function EmbeddedHockeyInventory({ sessionId }: { sessionId: string }) {
  const [available, setAvailable] = useState<{ market: boolean; sales: boolean }>();
  useEffect(() => {
    let active = true;
    void invoke<{ market: boolean; sales: boolean }>("hockey_saved_availability", { sessionId })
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
  const physical = useCallback<PhysicalTransport>(
    command => invoke("hockey_physical_command", { sessionId, command }),
    [sessionId],
  );
  return <ComcWorkspace physical={physical} inventory={load} market={available?.market ? market : undefined}
    sales={available?.sales ? sales : undefined} />;
}
