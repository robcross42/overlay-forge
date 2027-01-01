import { invoke } from "@tauri-apps/api/core";

/** Commands shared by the native Hockey Cards workspace and the browser administrator. */
export const browserHockeyCommands = [
  "hockey_saved_availability",
  "hockey_physical",
  "hockey_physical_prices_status",
  "hockey_physical_prices_start",
  "hockey_inventory_query",
  "hockey_saved_market",
  "hockey_saved_sales",
  "hockey_watchlist",
  "hockey_sync_status",
  "hockey_sync_start",
  "hockey_sync_stop",
  "hockey_sync_end",
  "hockey_search_profiles",
  "hockey_search_save",
  "hockey_search_delete",
  "hockey_search_collections",
  "hockey_search_save_collection",
  "hockey_search_delete_collection",
  "hockey_search_parse",
  "hockey_search_results",
  "hockey_search_collection_results",
  "hockey_browse_sets",
  "hockey_browse_cards",
  "hockey_watch_status",
  "hockey_watch_connect",
] as const;

export type BrowserHockeyCommand = typeof browserHockeyCommands[number];
export type HockeyCommand = BrowserHockeyCommand
  | "hockey_inventory_refresh" | "hockey_read_recent_sales"
  | "hockey_catalog_index_progress" | "hockey_catalog_index_step";

export interface HockeyTransport {
  command<T>(command: HockeyCommand, args?: Record<string, unknown>): Promise<T>;
}

export function nativeHockeyTransport(sessionId: string): HockeyTransport {
  return {
    command: <T>(command: HockeyCommand, args = {}) => invoke<T>(command, { ...args, sessionId }),
  };
}
