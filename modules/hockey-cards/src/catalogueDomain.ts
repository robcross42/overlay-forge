import { type Card } from "./domain";
export type CatalogueCard = {
  id: number;
  category: string;
  product_id: number;
  variant_id: number;
  family_id: number | null;
  family: string | null;
  variant_inspect: number;
  family_inspect: number;
  card: Card;
  subject_ids: number[];
  needs_review: number;
  notes: string;
  owned: number;
  evidence_count: number;
  inspection_reasons: string[];
};
export type Subject = {
  id: number;
  category: string;
  name: string;
  kind: string;
  aliases: string[];
};
export type Variant = {
  id: number;
  product_id: number;
  category: string;
  product: string;
  subset: string;
  parallel: string;
  family: string | null;
  family_id: number | null;
  inspect: number;
  family_inspect: number;
};
export type Source = {
  key: string;
  kind: string;
  data: Record<string, unknown>;
  recorded_at: string;
};
export type CatalogueSnapshot = {
  cards: CatalogueCard[];
  subjects: Subject[];
  variants: Variant[];
  threshold: number;
  unlinked_sources: Source[];
};
export type Evidence = {
  card_id: number;
  kind: string;
  provider: string;
  reference: string;
  amount: number;
  currency: string;
  occurred_on: string;
  condition: string;
  grading_company?: string;
  grade?: string;
  notes?: string;
  origin: string;
  source_key: string;
  source_id?: number | string;
  group?: number;
  quantity?: number;
};
export type CatalogueDetail = {
  selected: CatalogueCard;
  groups: CatalogueCard[][];
  evidence: Evidence[];
  sources: Source[];
  history: {
    entity: string;
    entity_id: string;
    before: unknown;
    after: unknown;
    recorded_at: string;
  }[];
};
export const catalogueName = (c: CatalogueCard) =>
  `${c.card.player} · ${c.card.season} ${c.card.set_name} ${c.card.subset} #${c.card.card_number} ${c.card.parallel}${c.card.print_run ? ` /${c.card.print_run}` : ""}`;
export const comparisonGroups = [
  "Exact card variant",
  "Same subject in this product",
  "Same product, subset and parallel · other subjects",
  "Broader subject or linked parallel family",
];
