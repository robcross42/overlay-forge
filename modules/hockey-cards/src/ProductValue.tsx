import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";

type Chase = {
  label: string;
  group: string;
  expected_count: number;
  expected_spend: number;
};
type Option = {
  item_id: string;
  kind: string;
  amount: number;
  currency: string;
  available: boolean;
  packs: number | null;
  expected_transferable: number | null;
  transferable_per_dollar: number | null;
  pack_savings_percent: number | null;
  chases: Chase[];
};
export type ProductSummary = {
  cards_per_pack: number | null;
  transferable_per_pack: number | null;
  fractional_per_pack: number | null;
  packs_per_box: number | null;
  boxes_per_case: number | null;
  packs_per_case: number | null;
  pros: string[];
  cons: string[];
  bonus: string[];
  official_text: string[];
  options: Option[];
  pulls: {
    label: string;
    group: string;
    numerator: number | null;
    denominator: number | null;
    scope: string;
    scope_source: string | null;
    print_run: number | null;
    guaranteed_quantity: number | null;
    raw_text: string;
    transferable_confirmed: boolean;
  }[];
  sources: { url: string; observed_on: string; note: string }[];
};
type Ranked = Option & { product_id: string; title: string };
export type ValueReport = {
  observed_at: string;
  discovered: number;
  available: number;
  ranked_products: number;
  products: {
    product_id: string;
    title: string;
    last_observed: string;
    summary: ProductSummary;
  }[];
  rankings: Ranked[];
  chase_rankings: (Chase & {
    product_id: string;
    title: string;
    kind: string;
    currency: string;
  })[];
};
export const money = (p: { amount: number; currency: string }) =>
  `${(p.amount / 100).toFixed(2)} ${p.currency}`;
const quantity = (n: number | null, digits = 2) =>
  n === null ? "Unknown" : Number(n.toFixed(digits)).toString();
function SourceLink({
  url,
  children,
}: {
  url: string;
  children: React.ReactNode;
}) {
  const [error, setError] = useState("");
  return (
    <>
      <button
        onClick={() =>
          void invoke("epack_open_source", { url }).catch((e) =>
            setError(String(e)),
          )
        }
      >
        {children}
      </button>
      {error && <p role="alert">{error}</p>}
    </>
  );
}
function Economics({ options }: { options: Option[] }) {
  return (
    <div className="table-wrap">
      <table aria-label="Purchase economics">
        <thead>
          <tr>
            <th>Purchase</th>
            <th>Price / stock</th>
            <th>Packs</th>
            <th>Expected transferable</th>
            <th>Cards per dollar</th>
            <th>Saving vs packs</th>
          </tr>
        </thead>
        <tbody>
          {[
            "PACK",
            "BOX",
            "CASE",
            ...new Set(
              options
                .map((o) => o.kind)
                .filter((kind) => !["PACK", "BOX", "CASE"].includes(kind)),
            ),
          ].flatMap((kind) => {
            const prices = options.filter((o) => o.kind === kind);
            return prices.length
              ? prices.map((o) => (
                  <tr key={o.item_id}>
                    <td>{kind}</td>
                    <td>
                      {money(o)} · {o.available ? "Available" : "Unavailable"}
                    </td>
                    <td>{quantity(o.packs)}</td>
                    <td>{quantity(o.expected_transferable)}</td>
                    <td>{quantity(o.transferable_per_dollar, 4)}</td>
                    <td>
                      {o.pack_savings_percent === null
                        ? "Unknown"
                        : `${o.pack_savings_percent.toFixed(1)}%`}
                    </td>
                  </tr>
                ))
              : [
                  <tr key={kind}>
                    <td>{kind}</td>
                    <td colSpan={5}>Unavailable</td>
                  </tr>,
                ];
          })}
        </tbody>
      </table>
    </div>
  );
}
export function ProductAnalysis({
  summary: s,
  productId,
  observed,
}: {
  summary: ProductSummary;
  productId: string;
  observed?: string;
}) {
  const keyOdds = ["Rookies", "Autographs", "Other chases"].flatMap((group) =>
    s.pulls
      .filter((p) => p.group === group && p.numerator !== null)
      .slice(0, 2),
  );
  return (
    <>
      <p>
        {quantity(s.cards_per_pack)} cards per pack ·{" "}
        {quantity(s.transferable_per_pack)} directly transferable ·{" "}
        {quantity(s.fractional_per_pack)} fractional/digital.
        {s.packs_per_box !== null && <> {s.packs_per_box} packs per box.</>}
        {s.packs_per_case !== null && <> {s.packs_per_case} packs per case.</>}
      </p>
      <h4>Pros</h4>
      <ul>
        {s.pros.length ? (
          s.pros.map((p) => <li key={p}>{p}</li>)
        ) : (
          <li>No confirmed advantage in the saved evidence.</li>
        )}
      </ul>
      <h4>Cons</h4>
      <ul>
        {s.cons.map((p) => (
          <li key={p}>{p}</li>
        ))}
        <li>
          Larger purchases increase total spend; average pull ratios do not
          guarantee a hit.
        </li>
      </ul>
      <h4>Key published odds</h4>
      {keyOdds.length ? (
        <ul>
          {keyOdds.map((p, i) => (
            <li key={i}>
              {p.label}: {p.numerator}:{p.denominator} ·{" "}
              {p.scope === "unknown"
                ? "scope unknown; no cost calculated"
                : `per ${p.scope}`}{" "}
              ·{" "}
              {p.transferable_confirmed
                ? "physical"
                : "transferability unresolved"}
            </li>
          ))}
        </ul>
      ) : (
        <p>No scoped pull ratios are saved for this product.</p>
      )}
      <Economics options={s.options} />
      <details>
        <summary>Combining and achievement rewards</summary>
        <p>
          These require extra cards, completed sets or other conditions. They
          are excluded from direct pack yield.
        </p>
        {s.bonus.length ? (
          s.bonus.map((b, i) => (
            <p key={i} style={{ whiteSpace: "pre-line" }}>
              {b}
            </p>
          ))
        ) : (
          <p>No reward details saved.</p>
        )}
      </details>
      <details>
        <summary>
          Detailed official odds and sources ({s.pulls.length} statements)
        </summary>
        <p>
          Individual subsets are separate. Categories can overlap and are never
          added together. Unknown scope and numbered print runs have no inferred
          pull cost.
        </p>
        <div className="table-wrap">
          <table>
            <thead>
              <tr>
                <th>Subset / insert</th>
                <th>Published ratio</th>
                <th>Scope</th>
                <th>Physical evidence</th>
                <th>Source statement</th>
              </tr>
            </thead>
            <tbody>
              {s.pulls.map((p, i) => (
                <tr key={i}>
                  <td>{p.label}</td>
                  <td>
                    {p.numerator !== null
                      ? `${p.numerator}:${p.denominator}`
                      : p.print_run !== null
                        ? `Numbered to ${p.print_run}; odds unknown`
                        : p.guaranteed_quantity !== null
                          ? `Guaranteed ${p.guaranteed_quantity}`
                          : "Unknown"}
                  </td>
                  <td title={p.scope_source ?? undefined}>{p.scope}</td>
                  <td>
                    {p.transferable_confirmed ? "Confirmed" : "Unresolved"}
                  </td>
                  <td>{p.raw_text}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
        <p>
          <SourceLink
            url={`https://www.upperdeckepack.com/Store/api/Store/GetFullProductDetailsById?productId=${encodeURIComponent(productId)}`}
          >
            Official product record
          </SourceLink>{" "}
          · snapshot observed {observed ?? "with last product sync"} UTC
        </p>
        {s.sources.map((source) => (
          <p key={source.url}>
            <SourceLink url={source.url}>
              Official Upper Deck announcement
            </SourceLink>{" "}
            · reviewed {source.observed_on}. {source.note}
          </p>
        ))}
        <details>
          <summary>Complete official odds text and notices</summary>
          {s.official_text.map((text, i) => (
            <p key={i} style={{ whiteSpace: "pre-line" }}>
              {text}
            </p>
          ))}
        </details>
      </details>
    </>
  );
}
function ProductDisclosure({
  product,
  unranked = false,
}: {
  product: ValueReport["products"][number];
  unranked?: boolean;
}) {
  const [expanded, setExpanded] = useState(false);
  return (
    <details onToggle={(e) => setExpanded(e.currentTarget.open)}>
      <summary>
        {product.title}
        {unranked ? " · unranked" : ""}
      </summary>
      {expanded && (
        <ProductAnalysis
          summary={product.summary}
          productId={product.product_id}
          observed={product.last_observed}
        />
      )}
    </details>
  );
}
export function ProductComparison({
  report: r,
  close,
}: {
  report: ValueReport;
  close: () => void;
}) {
  const [chaseGroup, setChaseGroup] = useState("Rookies");
  const leaders = r.rankings.filter(
    (row, i, rows) =>
      !rows
        .slice(0, i)
        .some((p) => p.kind === row.kind && p.currency === row.currency),
  );
  const incomplete = r.products.filter(
    (p) => !r.rankings.some((o) => o.product_id === p.product_id),
  );
  return (
    <section className="panel" aria-label="Full catalog value comparison">
      <div className="title-row">
        <h3>Value comparison</h3>
        <button onClick={close}>Close comparison</button>
      </div>
      <p>
        Discovery completed {r.observed_at} UTC · {r.discovered} discovered ·{" "}
        {r.available} currently stocked products · {r.ranked_products} with
        comparable direct yield. Individual price observation dates appear
        below. Sync products to refresh.
      </p>
      <p>
        Expected directly transferable cards per dollar measures card quantity.
        Rookie or autograph quality, resale value and profit are not estimated.
        Production averages are not guarantees; no independence assumption is
        used.
      </p>
      <h4>Shortlist by purchase size and currency</h4>
      {leaders.length ? (
        <ul>
          {leaders.map((p) => (
            <li key={`${p.kind}-${p.currency}`}>
              <strong>
                {p.kind} · {p.currency}: {p.title}
              </strong>{" "}
              — {quantity(p.transferable_per_dollar, 4)} cards per dollar,{" "}
              {quantity(p.expected_transferable)} transferable cards for{" "}
              {money(p)}.
            </li>
          ))}
        </ul>
      ) : (
        <p>No product has sufficiently complete transferable-yield evidence.</p>
      )}
      <details open>
        <summary>Ranked purchase options ({r.rankings.length})</summary>
        <div className="table-wrap">
          <table>
            <thead>
              <tr>
                <th>Product</th>
                <th>Purchase</th>
                <th>Price</th>
                <th>Expected transferable</th>
                <th>Cards per dollar</th>
                <th>Saving vs packs</th>
              </tr>
            </thead>
            <tbody>
              {r.rankings.map((p) => (
                <tr key={`${p.product_id}-${p.item_id}`}>
                  <td>{p.title}</td>
                  <td>{p.kind}</td>
                  <td>{money(p)}</td>
                  <td>{quantity(p.expected_transferable)}</td>
                  <td>{quantity(p.transferable_per_dollar, 4)}</td>
                  <td>
                    {p.pack_savings_percent === null
                      ? "Unknown"
                      : `${p.pack_savings_percent.toFixed(1)}%`}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </details>
      <h4>Separate chase comparisons</h4>
      <label>
        Chase category{" "}
        <select
          value={chaseGroup}
          onChange={(e) => setChaseGroup(e.target.value)}
        >
          {["Rookies", "Autographs", "Other chases"].map((g) => (
            <option key={g}>{g}</option>
          ))}
        </select>
      </label>
      <p>
        Expected spend for one specified physical pull is price divided by its
        expected count. Different subsets represent different cards; these
        figures are not a combined hit probability or a guarantee. Currency and
        purchase size remain separate.
      </p>
      <details>
        <summary>
          {chaseGroup}:{" "}
          {r.chase_rankings.filter((p) => p.group === chaseGroup).length}{" "}
          supported purchase / pull combinations
        </summary>
        <div className="table-wrap">
          <table>
            <thead>
              <tr>
                <th>Product</th>
                <th>Specified subset</th>
                <th>Purchase</th>
                <th>Expected pulls</th>
                <th>Expected spend per pull</th>
              </tr>
            </thead>
            <tbody>
              {r.chase_rankings
                .filter((p) => p.group === chaseGroup)
                .map((p, i) => (
                  <tr key={i}>
                    <td>{p.title}</td>
                    <td>{p.label}</td>
                    <td>{p.kind}</td>
                    <td>{quantity(p.expected_count, 4)}</td>
                    <td>
                      {p.expected_spend.toFixed(2)} {p.currency}
                    </td>
                  </tr>
                ))}
            </tbody>
          </table>
        </div>
      </details>
      <h4>Insufficient evidence ({incomplete.length} products)</h4>
      {incomplete.map((p) => (
        <ProductDisclosure key={p.product_id} product={p} unranked />
      ))}
      <h4>Ranked product pros, cons and evidence</h4>
      {r.products
        .filter((p) => !incomplete.includes(p))
        .map((p) => (
          <ProductDisclosure key={p.product_id} product={p} />
        ))}
    </section>
  );
}
