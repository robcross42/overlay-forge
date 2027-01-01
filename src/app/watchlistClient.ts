import type { HockeyTransport } from "./hockeyTransport";

export const tiers = { superstar: "Superstar", lower: "Lower tier", discovery: "Discovery" };
type Tier = Exclude<keyof typeof tiers, "discovery">;
type Band = { minCents: number; maxCents: number };
export type Player = {
  name: string; aliases: string[]; tier: Tier; enabled: boolean;
  minCents: number | null; maxCents: number | null;
  season: string; set: string; parallel: string; grade: string;
  rookie: boolean; auto: boolean; serial: boolean;
};
export type WatchConfig = {
  players: Player[]; superstar: Band; lower: Band;
  buyerFeeCents: number | null; sellingFeeBps: number;
  minimumComps: number; minimumProfitCents: number; minimumRoiBps: number;
  lookbackDays: number; ttlHours: number; scheduleHours: number | null;
  discoveryEnabled: boolean; discoveryLimit: number; discoveryHours: number | null;
};
export const scoreLabels = {
  candidate: "Strong candidate", review: "Review", insufficientComps: "Insufficient comps",
  missingCosts: "Confirm buyer cost", stale: "Stale ask or sales",
};
export type WatchRow = {
  matches: { player: string; tier: keyof typeof tiers }[];
  card: { title: string; sourceUrl: string; copiesForSale: number | null; askingCents: number };
  observedAt: string;
  listingsAt: string | null;
  priceLevels: { cents: number; copies: number }[];
  score: {
    buyerCostCents: number | null; priceChangeCents: number | null;
    comps: number; medianCents: number | null; latestCents: number | null; latestMaxCents: number | null;
    latestDate: string | null; daysSinceSale: number | null; salesPer30Days: number;
    profitCents: number | null; roiBps: number | null; fresh: boolean;
    status: keyof typeof scoreLabels; confidence: string;
  };
};
export type WatchResults = {
  rows: WatchRow[];
  summary: {
    startedAt: string | null; queried: number; eligible: number; verifiedAsks: number; rejected: Record<string, number>;
    reused: number; skipped: number; checked: number;
  };
};

export class WatchlistClient {
  constructor(private transport: HockeyTransport) {}
  load() {
    return this.transport.command<WatchConfig>("hockey_watchlist", { request: { action: "load" } });
  }
  save(config: WatchConfig) {
    return this.transport.command<WatchConfig>("hockey_watchlist", { request: { action: "save", config } });
  }
  results(discovery: boolean) {
    return this.transport.command<WatchResults>("hockey_watchlist", { request: { action: "results", discovery } });
  }
}
