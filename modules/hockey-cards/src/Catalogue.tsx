import { useEffect, useRef, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { money } from "./domain";
import { Field } from "./ResaleEditors";
import { CardResearch } from "./CardResearch";
import { type CollectionCard } from "./EpackCollection";
import {
  CatalogueCardEditor,
  SubjectEditor,
  EvidenceEditor,
} from "./CatalogueEditors";
import {
  catalogueName,
  comparisonGroups,
  type CatalogueSnapshot,
  type CatalogueDetail,
  type CatalogueCard,
  type Subject,
  type Source,
} from "./catalogueDomain";

export function Catalogue({ initialId }: { initialId?: number }) {
  const detailSection = useRef<HTMLElement>(null);
  const [data, setData] = useState<CatalogueSnapshot>({
    cards: [],
    subjects: [],
    variants: [],
    threshold: 25,
    unlinked_sources: [],
  });
  const [id, setId] = useState(initialId),
    [detail, setDetail] = useState<CatalogueDetail>(),
    [query, setQuery] = useState(""),
    [subject, setSubject] = useState(""),
    [product, setProduct] = useState(""),
    [variant, setVariant] = useState(""),
    [flagged, setFlagged] = useState(false),
    [review, setReview] = useState(false),
    [page, setPage] = useState(0);
  const [busy, setBusy] = useState(false),
    [error, setError] = useState(""),
    [notice, setNotice] = useState("");
  const [edit, setEdit] = useState<CatalogueCard | null>(),
    [subjectEdit, setSubjectEdit] = useState<Subject | null>(),
    [evidence, setEvidence] = useState(false);
  const [threshold, setThreshold] = useState("25");
  const [research, setResearch] = useState<{
      account: string;
      card: CollectionCard;
    }>(),
    [revision, setRevision] = useState(0);
  const refresh = async (selected = id) => {
    const next = await invoke<CatalogueSnapshot>("catalogue_snapshot");
    setData(next);
    setThreshold(String(next.threshold));
    if (selected)
      setDetail(
        await invoke<CatalogueDetail>("catalogue_detail", { id: selected }),
      );
  };
  const run = async (fn: () => Promise<void>) => {
    setBusy(true);
    setError("");
    setNotice("");
    try {
      await fn();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };
  useEffect(() => {
    if (isTauri()) void run(() => refresh());
  }, []);
  useEffect(() => {
    setDetail(undefined);
    if (id)
      void run(async () =>
        setDetail(await invoke<CatalogueDetail>("catalogue_detail", { id })),
      );
  }, [id]);
  useEffect(
    () => setPage(0),
    [query, subject, product, variant, flagged, review],
  );
  useEffect(() => {
    if (detail?.selected.id)
      detailSection.current?.scrollIntoView({ block: "start" });
  }, [detail?.selected.id]);
  const filtered = data.cards.filter(
    (c) =>
      (!subject || c.subject_ids.includes(Number(subject))) &&
      (!product || c.product_id === Number(product)) &&
      (!variant || c.variant_id === Number(variant)) &&
      (!flagged || c.inspection_reasons.length > 0) &&
      (!review || c.needs_review === 1) &&
      `${catalogueName(c)} ${c.category} ${c.family ?? ""} ${data.subjects
        .filter((s) => c.subject_ids.includes(s.id))
        .flatMap((s) => [s.name, ...s.aliases])
        .join(" ")}`
        .toLowerCase()
        .includes(query.toLowerCase()),
  );
  const products = Array.from(
    new Map(
      data.variants.map((v) => [v.product_id, `${v.category} · ${v.product}`]),
    ).entries(),
  );
  const selected = detail?.selected;
  return (
    <section className="panel catalogue-workspace" aria-busy={busy}>
      {busy && <p role="status">Loading catalogue…</p>}
      {error && (
        <p className="error" role="alert">
          {error}
        </p>
      )}
      {notice && <p role="status">{notice}</p>}
      <fieldset disabled={busy || !isTauri()}>
        <div className="compact-toolbar">
          <button className="primary" onClick={() => setEdit(null)}>
            Add research-only card
          </button>
          <button onClick={() => setSubjectEdit(null)}>Add subject</button>
          <button onClick={() => void run(() => refresh())}>
            Refresh catalogue
          </button>
        </div>
        <div className="compact-form">
          <Field title="Search subjects, cards and families">
            <input value={query} onChange={(e) => setQuery(e.target.value)} />
          </Field>
          <Field title="Subject">
            <select
              value={subject}
              onChange={(e) => setSubject(e.target.value)}
            >
              <option value="">All subjects</option>
              {data.subjects.map((s) => (
                <option key={s.id} value={s.id}>
                  {s.name} · {s.category} · #{s.id}
                </option>
              ))}
            </select>
          </Field>
          <Field title="Product">
            <select
              value={product}
              onChange={(e) => {
                setProduct(e.target.value);
                setVariant("");
              }}
            >
              <option value="">All products</option>
              {products.map(([id, name]) => (
                <option key={id} value={id}>
                  {name}
                </option>
              ))}
            </select>
          </Field>
          <Field title="Exact parallel">
            <select
              value={variant}
              onChange={(e) => setVariant(e.target.value)}
            >
              <option value="">All parallels</option>
              {data.variants
                .filter((v) => !product || v.product_id === Number(product))
                .map((v) => (
                  <option key={v.id} value={v.id}>
                    {v.product} · {v.subset || "base"} ·{" "}
                    {v.parallel || "no parallel"}
                  </option>
                ))}
            </select>
          </Field>
        </div>
        <div className="catalogue-checks">
          <label>
            <input
              type="checkbox"
              checked={flagged}
              onChange={(e) => setFlagged(e.target.checked)}
            />
            Needs inspection
          </label>
          <label>
            <input
              type="checkbox"
              checked={review}
              onChange={(e) => setReview(e.target.checked)}
            />
            Identity needs confirmation
          </label>
        </div>
        <form
          className="compact-toolbar"
          onSubmit={(e) => {
            e.preventDefault();
            void run(async () => {
              await invoke("catalogue_threshold", {
                threshold: Number(threshold),
              });
              await refresh();
            });
          }}
        >
          <label>
            Print-run inspection threshold{" "}
            <input
              className="short-input"
              type="number"
              min="0"
              max="1000000"
              value={threshold}
              onChange={(e) => setThreshold(e.target.value)}
            />
          </label>
          <button>Save threshold</button>
          <small>
            0 disables the numerical flag. Marked parallels remain flagged.
          </small>
        </form>
      </fieldset>
      <p>
        {filtered.length} card identities ·{" "}
        {filtered.reduce((n, c) => n + c.owned, 0)} owned copies ·{" "}
        {filtered.reduce((n, c) => n + c.evidence_count, 0)} linked evidence
        records
      </p>
      <div className="table-scroll">
        <table>
          <thead>
            <tr>
              <th>Card</th>
              <th>Owned</th>
              <th>Evidence</th>
              <th>Inspection / identity</th>
            </tr>
          </thead>
          <tbody>
            {filtered.slice(page * 50, page * 50 + 50).map((c) => (
              <tr key={c.id}>
                <td>
                  <button className="link-button" onClick={() => setId(c.id)}>
                    {catalogueName(c)}
                  </button>
                  <small>
                    {c.category} · #{c.id}
                  </small>
                </td>
                <td>{c.owned}</td>
                <td>{c.evidence_count}</td>
                <td>
                  {c.inspection_reasons.map((r) => (
                    <small key={r}>{r}</small>
                  ))}
                  {c.needs_review === 1 && (
                    <small>Identity needs confirmation</small>
                  )}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <div className="compact-toolbar">
        <button disabled={page === 0} onClick={() => setPage((p) => p - 1)}>
          Previous
        </button>
        <span>Page {page + 1}</span>
        <button
          disabled={(page + 1) * 50 >= filtered.length}
          onClick={() => setPage((p) => p + 1)}
        >
          Next
        </button>
      </div>
      <details>
        <summary>Subjects and aliases</summary>
        {data.subjects
          .filter((s) => !subject || s.id === Number(subject))
          .map((s) => (
            <div className="compact-toolbar" key={s.id}>
              <span>
                {s.name} · {s.category} · {s.kind} · aliases:{" "}
                {s.aliases.join(", ")}
              </span>
              <button onClick={() => setSubjectEdit(s)}>
                Edit subject #{s.id}
              </button>
            </div>
          ))}
      </details>
      {data.unlinked_sources.length > 0 && (
        <details>
          <summary>
            Unlinked source records · {data.unlinked_sources.length}
          </summary>
          {data.unlinked_sources.map((s) => (
            <SourceLink
              key={s.key}
              source={s}
              cards={data.cards}
              busy={busy}
              onSave={(cardId, confirmed) =>
                run(async () => {
                  await invoke("catalogue_link_source", {
                    sourceKey: s.key,
                    cardId,
                    confirmed,
                  });
                  await refresh();
                })
              }
            />
          ))}
        </details>
      )}
      {selected && detail && (
        <section
          ref={detailSection}
          className="catalogue-detail"
          aria-label="Catalogue card details"
        >
          <div className="compact-toolbar">
            <h2>{catalogueName(selected)}</h2>
            <button
              onClick={() => {
                setId(undefined);
                setDetail(undefined);
              }}
            >
              Close details
            </button>
          </div>
          <p>
            {selected.owned} owned · {selected.evidence_count} evidence records
            ·{" "}
            {selected.needs_review === 1
              ? "Identity needs confirmation"
              : "Identity linked"}
          </p>
          <p>{selected.notes}</p>
          <p>
            Subjects:{" "}
            {data.subjects
              .filter((s) => selected.subject_ids.includes(s.id))
              .map((s) => `${s.name} (#${s.id})`)
              .join(", ") || "Unresolved"}
          </p>
          <div className="compact-toolbar">
            <button onClick={() => setEdit(selected)}>
              Edit identity / subject links
            </button>
            <button
              disabled={selected.needs_review === 1}
              onClick={() => setEvidence(true)}
            >
              Record evidence
            </button>
          </div>
          <div className="compact-toolbar">
            <button
              disabled={busy || selected.needs_review === 1}
              onClick={() =>
                void run(async () =>
                  setResearch(
                    await invoke("catalogue_open_research", {
                      id: selected.id,
                      sourceKey: null,
                    }),
                  ),
                )
              }
            >
              Research this card
            </button>
            {detail.sources
              .filter((s) => s.kind === "research")
              .map((s) => (
                <button
                  disabled={busy}
                  key={s.key}
                  onClick={() =>
                    void run(async () =>
                      setResearch(
                        await invoke("catalogue_open_research", {
                          id: selected.id,
                          sourceKey: s.key,
                        }),
                      ),
                    )
                  }
                >
                  Open saved research · {String(s.data.account)} /{" "}
                  {String(s.data.template)}
                </button>
              ))}
          </div>
          <VariantEditor
            key={`${selected.variant_id}-${selected.family}-${selected.variant_inspect}-${selected.family_inspect}`}
            card={selected}
            busy={busy}
            save={(family, inspect, familyInspect) =>
              run(async () => {
                await invoke("catalogue_set_variant", {
                  id: selected.variant_id,
                  family,
                  inspect,
                  familyInspect,
                });
                await refresh();
              })
            }
          />
          <p>
            Comparisons retain their differences. Inspection flags indicate
            research priority, not price or value. Evidence amounts remain in
            their original currency.
          </p>
          {comparisonGroups.map((label, index) => (
            <details key={label} open={index === 0}>
              <summary>
                {label} · {detail.groups[index].length} cards
              </summary>
              {detail.groups[index].map((c) => (
                <div className="history" key={c.id}>
                  <button className="link-button" onClick={() => setId(c.id)}>
                    {catalogueName(c)}
                  </button>
                  <small>
                    {c.card.autograph ? "Autograph" : "No autograph recorded"} ·{" "}
                    {c.card.memorabilia
                      ? "Memorabilia"
                      : "No memorabilia recorded"}{" "}
                    · {c.card.patch ? "Patch" : "No patch recorded"} ·{" "}
                    {c.card.print_run
                      ? `/${c.card.print_run}`
                      : "Print run unknown"}
                  </small>
                  <EvidenceTable
                    evidence={detail.evidence.filter((e) => e.card_id === c.id)}
                  />
                </div>
              ))}
            </details>
          ))}
          <details>
            <summary>Original source associations</summary>
            {detail.sources.map((s) => (
              <SourceLink
                key={s.key}
                source={s}
                cards={data.cards}
                currentId={selected.id}
                busy={busy}
                onSave={(cardId, confirmed) =>
                  run(async () => {
                    await invoke("catalogue_link_source", {
                      sourceKey: s.key,
                      cardId,
                      confirmed,
                    });
                    await refresh();
                  })
                }
              />
            ))}
            {detail.sources.length === 0 && (
              <p>Research-only card; no imported source association.</p>
            )}
          </details>
          <details>
            <summary>Catalogue correction history</summary>
            {detail.history.map((h, i) => (
              <div className="history" key={i}>
                <strong>
                  {h.recorded_at} · {h.entity} · {h.entity_id}
                </strong>
                <pre>
                  {JSON.stringify(
                    { before: h.before, after: h.after },
                    null,
                    2,
                  )}
                </pre>
              </div>
            ))}
          </details>
        </section>
      )}
      {edit !== undefined && (
        <CatalogueCardEditor
          initial={edit ?? undefined}
          subjects={data.subjects}
          onClose={() => setEdit(undefined)}
          onSaved={(newId) => {
            setEdit(undefined);
            setId(newId);
            void run(() => refresh(newId));
          }}
        />
      )}
      {subjectEdit !== undefined && (
        <SubjectEditor
          initial={subjectEdit ?? undefined}
          onClose={() => setSubjectEdit(undefined)}
          onSaved={() => {
            setSubjectEdit(undefined);
            void run(() => refresh());
          }}
        />
      )}
      {evidence && selected && (
        <EvidenceEditor
          cardId={selected.id}
          onClose={() => setEvidence(false)}
          onSaved={() => {
            setEvidence(false);
            void run(() => refresh());
          }}
        />
      )}
      {research && (
        <CardResearch
          account={research.account}
          card={research.card}
          revision={revision}
          onClose={() => {
            setResearch(undefined);
            void run(() => refresh());
          }}
          onChanged={() => setRevision((r) => r + 1)}
          scanBusy={busy}
          onRefresh={() =>
            run(async () => {
              await invoke("research_scan", {
                account: research.account,
                templates: [research.card.template_id],
              });
              setRevision((r) => r + 1);
            })
          }
        />
      )}
    </section>
  );
}

function EvidenceTable({
  evidence,
}: {
  evidence: CatalogueDetail["evidence"];
}) {
  if (!evidence.length) return <small>No saved evidence.</small>;
  const types = ["confirmed_sale", "owner_sale", "reported_sale", "asking"];
  return (
    <div className="table-scroll">
      <table>
        <thead>
          <tr>
            <th>Evidence</th>
            <th>Amount</th>
            <th>Date</th>
            <th>Condition / grade</th>
            <th>Source</th>
          </tr>
        </thead>
        <tbody>
          {[...evidence]
            .sort(
              (a, b) =>
                types.indexOf(a.kind) - types.indexOf(b.kind) ||
                b.occurred_on.localeCompare(a.occurred_on),
            )
            .map((e, i) => (
              <tr key={i}>
                <td>
                  {e.kind.replaceAll("_", " ")}
                  <small>{e.origin}</small>
                </td>
                <td>
                  {money(e.amount, e.currency)}
                  {e.quantity && <small>Total for {e.quantity} copies</small>}
                </td>
                <td>{e.occurred_on}</td>
                <td>
                  {e.condition || "Unknown"} {e.grading_company} {e.grade}
                </td>
                <td>
                  {e.provider} · {e.reference}
                  <small>{e.notes}</small>
                </td>
              </tr>
            ))}
        </tbody>
      </table>
    </div>
  );
}
function VariantEditor({
  card,
  busy,
  save,
}: {
  card: CatalogueCard;
  busy: boolean;
  save: (
    family: string,
    inspect: boolean,
    familyInspect: boolean,
  ) => Promise<void>;
}) {
  const [family, setFamily] = useState(card.family ?? ""),
    [inspect, setInspect] = useState(card.variant_inspect === 1),
    [familyInspect, setFamilyInspect] = useState(card.family_inspect === 1);
  return (
    <details>
      <summary>Parallel family and inspection settings</summary>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void save(family, inspect, familyInspect);
        }}
      >
        <fieldset disabled={busy}>
          <Field title="Optional family name (shared across products)">
            <input value={family} onChange={(e) => setFamily(e.target.value)} />
          </Field>
          <div className="catalogue-checks">
            <label>
              <input
                type="checkbox"
                checked={inspect}
                onChange={(e) => setInspect(e.target.checked)}
              />
              Mark this exact product/subset/parallel
            </label>
            <label>
              <input
                type="checkbox"
                checked={familyInspect}
                onChange={(e) => setFamilyInspect(e.target.checked)}
              />
              Mark the entire named family
            </label>
          </div>
          <p>
            These settings apply to every card in the corresponding variant or
            family. Empty family removes the family link.
          </p>
          <button>Save parallel settings</button>
        </fieldset>
      </form>
    </details>
  );
}
function SourceLink({
  source,
  cards,
  currentId,
  busy,
  onSave,
}: {
  source: Source;
  cards: CatalogueCard[];
  currentId?: number;
  busy: boolean;
  onSave: (id: number | null, confirmed: boolean) => Promise<void>;
}) {
  const [target, setTarget] = useState(currentId ? String(currentId) : ""),
    [confirmed, setConfirmed] = useState(false);
  return (
    <div className="history">
      <strong>{source.key}</strong>
      <pre>{JSON.stringify(source.data, null, 2)}</pre>
      <fieldset disabled={busy}>
        <Field title="Catalogue identity association">
          <select
            value={target}
            onChange={(e) => {
              setTarget(e.target.value);
              setConfirmed(false);
            }}
          >
            <option value="">Unlinked</option>
            {cards.map((c) => (
              <option key={c.id} value={c.id}>
                #{c.id} · {catalogueName(c)}
              </option>
            ))}
          </select>
        </Field>
        <label className="catalogue-check">
          <input
            type="checkbox"
            checked={confirmed}
            onChange={(e) => setConfirmed(e.target.checked)}
          />
          I confirm this link or unlink. The original inventory record will be
          preserved.
        </label>
        <button
          disabled={!confirmed}
          onClick={() => void onSave(target ? Number(target) : null, confirmed)}
        >
          Save association
        </button>
      </fieldset>
    </div>
  );
}

export function RelatedResearch({
  holdingId,
  onOpen,
}: {
  holdingId: number;
  onOpen: (id: number) => void;
}) {
  const [detail, setDetail] = useState<CatalogueDetail>(),
    [error, setError] = useState("");
  useEffect(() => {
    let active = true;
    void invoke<number | null>("catalogue_for_holding", { holdingId })
      .then(async (id) => {
        if (id && active) {
          const d = await invoke<CatalogueDetail>("catalogue_detail", { id });
          if (active) setDetail(d);
        }
      })
      .catch((e) => {
        if (active) setError(String(e));
      });
    return () => {
      active = false;
    };
  }, [holdingId]);
  return (
    <details>
      <summary>Related research</summary>
      {error && <p className="error">{error}</p>}
      {detail ? (
        <>
          <p>
            {detail.selected.inspection_reasons.join(" · ") ||
              "No inspection flag"}
          </p>
          {comparisonGroups.map((g, i) => (
            <p key={g}>
              {g}: {detail.groups[i].length} cards ·{" "}
              {detail.evidence.filter((e) => e.group === i).length} evidence
              records
            </p>
          ))}
          <button onClick={() => onOpen(detail.selected.id)}>
            Open research catalogue
          </button>
        </>
      ) : (
        <p>
          No linked catalogue identity. Review source associations in Research
          catalogue.
        </p>
      )}
    </details>
  );
}
