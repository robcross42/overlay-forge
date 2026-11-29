export const locations = [
  "physical",
  "upper_deck_epack",
  "comc",
  "pending_transfer",
  "shipped",
  "unknown",
  "other",
];
export const label = (s: string) => s.replaceAll("_", " ");
export interface PriceRun {
  updated: number;
  missing_evidence: number;
  processed: number;
  total: number;
  cancelled: boolean;
  failures?: { position: number; error: string }[];
}
export const priceSummary = (r: PriceRun) =>
  `${r.cancelled ? "Cancelled" : "Finished"}: ${r.updated} estimates refreshed; ${r.missing_evidence} need evidence; ${r.failures?.length ?? 0} failed. Reviewed ${r.processed} of ${r.total} manual inventory positions using saved sale evidence.`;
export function cents(text: string): number {
  if (!/^\d+(\.\d{1,2})?$/.test(text))
    throw new Error(
      "Enter a nonnegative amount with at most two decimal places.",
    );
  const [whole, fraction = ""] = text.split(".");
  const result = Number(whole) * 100 + Number(fraction.padEnd(2, "0"));
  if (!Number.isSafeInteger(result) || result > 1_000_000_000)
    throw new Error("Amount exceeds supported range.");
  return result;
}
export const money = (amount: number | null, currency: string | null) =>
  amount === null || !currency
    ? "Not priced"
    : `${currency} ${(amount / 100).toLocaleString("en-CA", { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`;
export interface Card {
  player: string;
  team: string;
  season: string;
  manufacturer: string;
  brand: string;
  set_name: string;
  subset: string;
  card_number: string;
  parallel: string;
  rookie: boolean;
  autograph: boolean;
  memorabilia: boolean;
  patch: boolean;
  insert: boolean;
  print_run: number | null;
}
export interface Position {
  card: Card;
  quantity: number;
  serial: number | null;
  grading_company: string;
  grade: string;
  condition: string;
  location: string;
  status: string;
  source: string;
  source_id: string | null;
  notes: string;
  sale_amount: number | null;
  sale_currency: string;
}
export const emptyPosition = (): Position => ({
  card: {
    player: "",
    team: "",
    season: "",
    manufacturer: "Upper Deck",
    brand: "",
    set_name: "",
    subset: "",
    card_number: "",
    parallel: "",
    rookie: false,
    autograph: false,
    memorabilia: false,
    patch: false,
    insert: false,
    print_run: null,
  },
  quantity: 1,
  serial: null,
  grading_company: "",
  grade: "",
  condition: "raw",
  location: "physical",
  status: "owned",
  source: "manual",
  source_id: null,
  notes: "",
  sale_amount: null,
  sale_currency: "CAD",
});
export interface Item {
  id: number;
  data: Position;
  amount: number | null;
  currency: string | null;
  confidence: string | null;
}
export interface Snapshot {
  items: Item[];
  total: number;
  totals: {
    currency: string;
    location: string;
    amount: number;
    priced_positions: number;
  }[];
  proceeds: { currency: string; amount: number }[];
  counts: { positions: number; cards: number; unpriced: number }[];
  runs: { id: number; result: string; recorded_at: string }[];
  providers: { name: string; available: boolean; reason: string }[];
}
