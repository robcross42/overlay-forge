import { type Card, emptyPosition } from "./domain";
import { type CollectionCard } from "./EpackCollection";
export type Holding = {
  id: number | null;
  marketplace: string;
  item_id: string;
  card: Card;
  quantity: number;
  serial: number | null;
  grading_company: string;
  grade: string;
  condition: string;
  url: string;
  listing_status: string;
  asking_amount: number | null;
  currency: string;
  acquisition_kind: string;
  acquisition_source: string;
  acquired_on: string;
  acquisition_unit_cost: number | null;
  acquisition_currency: string;
  purchase_group: string;
  notes: string;
};
export type HoldingRow = Holding & {
  missing_since: string | null;
  reconciled_at: string;
  research_template: string;
};
export type Activity = {
  id: number | null;
  holding_id: number | null;
  kind: string;
  marketplace: string;
  reference: string;
  occurred_on: string;
  status: string;
  amount: number | null;
  currency: string;
  quantity: number;
  charges: { label: string; amount: number }[];
  received_on: string;
  received_amount: number | null;
  received_currency: string;
  cad_rate: number | null;
  rate_on: string;
  actual_cad: number | null;
  balance_available: number | null;
  balance_withdrawable: number | null;
  hold_verified: boolean;
  hold_start: string;
  hold_days: number | null;
  hold_rule: string;
  notes: string;
};
export type ActivityRow = Activity & {
  net: number | null;
  profit: number | null;
  cad_equivalent: number | null;
  cad_basis: string;
  estimated_available_on: string | null;
  holding_name?: string;
  acquisition_kind?: string;
};
export type Summary = {
  acquisition_kind: string;
  known_cost_sales: number;
  marketplace: string;
  currency: string;
  gross: number;
  fees: number;
  net: number;
  profit_known: number;
  unknown_cost_sales: number;
  withdrawal_charges: number;
  cash_received: number;
};
export type Snapshot = {
  holdings: HoldingRow[];
  events: ActivityRow[];
  summaries: Summary[];
};
export type Historical = {
  account: string;
  template: string;
  card: CollectionCard;
};
export type Detail = {
  holding: Holding;
  research_card: CollectionCard;
  research_versions: CollectionCard[];
  links: Historical[];
  history: { entity: string; data: unknown; recorded_at: string }[];
};
export const importFields = [
  "marketplace",
  "item_id",
  "player",
  "season",
  "manufacturer",
  "brand",
  "set_name",
  "subset",
  "card_number",
  "parallel",
  "print_run",
  "rookie",
  "autograph",
  "memorabilia",
  "patch",
  "insert",
  "quantity",
  "serial",
  "grading_company",
  "grade",
  "condition",
  "url",
  "listing_status",
  "asking_amount",
  "currency",
  "acquisition_kind",
  "acquisition_source",
  "acquired_on",
  "acquisition_unit_cost",
  "acquisition_currency",
  "purchase_group",
  "notes",
];
export type ImportRequest = {
  text: string;
  marketplace: string;
  complete: boolean;
  mapping: Record<string, string>;
};
export type Preview = {
  headers: string[];
  candidates: { holding: Holding; meta: { row: number; status: string } }[];
  errors: { row: number; message: string }[];
  new: number;
  changed: number;
  unchanged: number;
  missing: number[];
  fingerprint: string;
};
export const today = () => new Date().toLocaleDateString("en-CA");
export const holdingName = (h: Holding) =>
  `${h.card.player} · ${h.card.season} ${h.card.set_name} #${h.card.card_number} ${h.card.parallel}`;
export const platform = (v: string) =>
  v === "comc" ? "COMC" : "The Authority";
export const freshHolding = (): Holding => ({
  id: null,
  marketplace: "comc",
  item_id: "",
  card: emptyPosition().card,
  quantity: 1,
  serial: null,
  grading_company: "",
  grade: "",
  condition: "raw",
  url: "",
  listing_status: "unknown",
  asking_amount: null,
  currency: "USD",
  acquisition_kind: "existing_collection",
  acquisition_source: "",
  acquired_on: "",
  acquisition_unit_cost: null,
  acquisition_currency: "USD",
  purchase_group: "",
  notes: "",
});
export const freshEvent = (kind: string, holding?: Holding): Activity => ({
  id: null,
  holding_id: holding?.id ?? null,
  kind,
  marketplace: holding?.marketplace ?? "comc",
  reference: "",
  occurred_on: today(),
  status: (
    {
      listing: "listed",
      offer: "pending",
      sale: "completed",
      withdrawal: "requested",
      balance: "observed",
    } as Record<string, string>
  )[kind],
  amount: kind === "listing" ? (holding?.asking_amount ?? null) : null,
  currency: holding?.currency ?? "USD",
  quantity: 1,
  charges: [],
  received_on: "",
  received_amount: null,
  received_currency: "CAD",
  cad_rate: null,
  rate_on: "",
  actual_cad: null,
  balance_available: null,
  balance_withdrawable: null,
  hold_verified: false,
  hold_start: "",
  hold_days: 45,
  hold_rule: "",
  notes: "",
});
export const holdingInput = (v: Holding): Holding =>
  Object.fromEntries(
    Object.entries(v).filter(([k]) => Object.keys(freshHolding()).includes(k)),
  ) as Holding;
export const eventInput = (v: Activity): Activity =>
  Object.fromEntries(
    Object.entries(v).filter(([k]) =>
      Object.keys(freshEvent("sale")).includes(k),
    ),
  ) as Activity;
