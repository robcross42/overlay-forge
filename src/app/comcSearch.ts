import type { HockeyTransport } from "./hockeyTransport";
import { useEffect, useState } from "react";

export type SearchCriteria = {
  year: number | null;
  set: string | null;
  autographed: boolean;
  rookieCard: boolean;
  serialNumbered: boolean;
  matchAll: boolean;
  available: boolean;
  onSale: boolean;
  auction: boolean;
  buyNow: boolean;
};

export type SearchProfile = {
  id: number;
  name: string;
  criteria: SearchCriteria;
};

export type SearchCollection = {
  id: number;
  name: string;
  profileIds: number[];
};

export type SearchResultTarget =
  | { criteria: SearchCriteria }
  | { collection: SearchCollection };

export type SearchSelection = {
  profileIds: number[];
  collectionIds?: number[];
  criteria?: SearchCriteria;
  includeBroad: boolean;
};

export type BrowseSet = {
  path: string;
  name: string;
  count: number;
};

export type SalesActivity = {
  evidence: {
    asOf: string;
    latestSaleOn: string | null;
    noRecordedSales: boolean;
    counts: { days: number; count: number; complete: boolean }[];
  };
  checkedAt: string;
  deferralReason?: "inactive" | "noRecordedSales" | "lowVolume" | null;
  recheckAt?: string | null;
};

export const comcDollars = new Intl.NumberFormat("en-US", { style: "currency", currency: "USD" });

export type SavedSalePrice = {
  soldOn: string;
  priceCents: number;
};

export type ListingPriceComparison = "rainbow" | "lower" | "similar" | "unknown" | "higher";

export type BrowseCard = {
  catalogId: string;
  title: string;
  sourceUrl: string;
  askingCents: number | null;
  copiesForSale: number | null;
  observedAt: string | null;
  listingFormat?: "fixedPrice" | "auction" | "unknown" | null;
  listingUrl?: string | null;
  priceDeferral?: {
    soldOn: string;
    priceCents: number;
    checkedAt: string;
    recheckAt: string;
    reason: "belowMinimum" | "aboveMaximum";
  } | null;
  salesActivity?: SalesActivity | null;
  priceComparison?: ListingPriceComparison;
  scanDetails?: {
    ownedCopies: number;
    salePrices: SavedSalePrice[];
  };
};

export type BrowseCardPage = {
  includesSavedCards?: boolean;
  total: number;
  offset: number;
  pageSize: number;
  rows: BrowseCard[];
};

const currentYear = new Date().getFullYear();
export const hockeyYears = Array.from({ length: Math.max(1, currentYear - 2019) }, (_, index) => currentYear - index);

export function newSearchCriteria(year: number | null = currentYear, set: string | null = null): SearchCriteria {
  return {
    year,
    set,
    autographed: false,
    rookieCard: false,
    serialNumbered: false,
    matchAll: false,
    available: false,
    onSale: false,
    auction: false,
    buyNow: false,
  };
}

export function setLabel(path: string) {
  return path.replace(/_/g, " ").replace(/\//g, " / ");
}

export function describeCriteria(criteria: SearchCriteria) {
  const attributes = [
    criteria.autographed && "Autographed",
    criteria.rookieCard && "Rookie Card",
    criteria.serialNumbered && "Serial Numbered",
  ].filter(Boolean).join(criteria.matchAll ? " + " : " or ");
  const listing = criteria.auction ? (criteria.buyNow ? "Auction + Buy Now" : "Auction") : "Buy Now";
  return [
    criteria.set ? setLabel(criteria.set) : criteria.year ?? "2020 onward",
    attributes,
    criteria.onSale && !criteria.available ? "On Sale" : "",
    listing,
  ].filter(Boolean).join(" · ");
}

export function searchError(cause: unknown, fallback: string) {
  return typeof cause === "string" ? cause : cause instanceof Error ? cause.message : fallback;
}

type SetState = {
  transport: HockeyTransport;
  key: string;
  sets?: BrowseSet[];
  error?: string;
};

export function useIndexedSets(transport: HockeyTransport, year: number | null, enabled: boolean, revision: number): SetState {
  const key = `${year}:${revision}`;
  const [state, setState] = useState<SetState>();
  useEffect(() => {
    if (!enabled || year === null) return;
    let active = true;
    setState({ transport, key });
    void transport.command<BrowseSet[]>("hockey_browse_sets", { year }).then(
      sets => { if (active) setState({ transport, key, sets }); },
      cause => { if (active) setState({ transport, key, error: searchError(cause, "Could not load indexed products.") }); },
    );
    return () => { active = false; };
  }, [key, enabled, transport, year]);

  return state?.transport === transport && state.key === key && enabled ? state : { transport, key };
}

export function observedTime(value: string) {
  return new Date(value.replace(" ", "T") + (/Z$|[+-]\d{2}:\d{2}$/.test(value) ? "" : "Z"));
}
