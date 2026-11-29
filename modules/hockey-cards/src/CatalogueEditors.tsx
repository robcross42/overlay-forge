import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { DetailDialog } from "./DetailDialog";
import { emptyPosition, type Card } from "./domain";
import { Field, Amount } from "./ResaleEditors";
import { type CatalogueCard, type Subject } from "./catalogueDomain";

export function CatalogueCardEditor({
  initial,
  subjects,
  onClose,
  onSaved,
}: {
  initial?: CatalogueCard;
  subjects: Subject[];
  onClose: () => void;
  onSaved: (id: number) => void;
}) {
  const [card, setCard] = useState<Card>(
    initial?.card ?? { ...emptyPosition().card, manufacturer: "" },
  );
  const [category, setCategory] = useState(initial?.category ?? "hockey"),
    [notes, setNotes] = useState(initial?.notes ?? "");
  const [ids, setIds] = useState(initial?.subject_ids ?? []),
    [confirmed, setConfirmed] = useState(false);
  const [busy, setBusy] = useState(false),
    [error, setError] = useState("");
  const fields = [
    "player",
    "season",
    "manufacturer",
    "brand",
    "set_name",
    "subset",
    "card_number",
    "parallel",
    "team",
  ] as const;
  const flags = [
    "rookie",
    "autograph",
    "memorabilia",
    "patch",
    "insert",
  ] as const;
  return (
    <DetailDialog
      title={initial ? "Edit catalogue identity" : "Add research-only card"}
      onClose={onClose}
    >
      <form
        onSubmit={async (e) => {
          e.preventDefault();
          setBusy(true);
          setError("");
          try {
            const id = await invoke<number>("catalogue_save_card", {
              input: {
                id: initial?.id ?? null,
                category,
                card,
                subject_ids: ids,
                notes,
                confirmed,
              },
            });
            onSaved(id);
          } catch (e) {
            setError(String(e));
          } finally {
            setBusy(false);
          }
        }}
      >
        <h2>
          {initial ? "Edit catalogue identity" : "Add research-only card"}
        </h2>
        <p>
          Catalogue corrections preserve original imported records. This form
          does not add owned inventory.
        </p>
        {error && (
          <p role="alert" className="error">
            {error}
          </p>
        )}
        <fieldset disabled={busy}>
          <div className="compact-form">
            <Field title="Category">
              <input
                required
                value={category}
                onChange={(e) => {
                  setCategory(e.target.value);
                  setIds([]);
                }}
              />
            </Field>
            {fields.map((k) => (
              <Field
                key={k}
                title={
                  k === "player" ? "Subject as printed" : k.replaceAll("_", " ")
                }
              >
                <input
                  required={[
                    "player",
                    "season",
                    "manufacturer",
                    "set_name",
                    "card_number",
                  ].includes(k)}
                  value={card[k]}
                  onChange={(e) =>
                    setCard((c) => ({ ...c, [k]: e.target.value }))
                  }
                />
              </Field>
            ))}
            <Field title="Known print run (blank if unknown)">
              <input
                type="number"
                min="1"
                max="1000000"
                value={card.print_run ?? ""}
                onChange={(e) =>
                  setCard((c) => ({
                    ...c,
                    print_run:
                      e.target.value === "" ? null : Number(e.target.value),
                  }))
                }
              />
            </Field>
          </div>
          <div className="catalogue-checks">
            {flags.map((k) => (
              <label key={k}>
                <input
                  type="checkbox"
                  checked={card[k]}
                  onChange={(e) =>
                    setCard((c) => ({ ...c, [k]: e.target.checked }))
                  }
                />
                {k}
              </label>
            ))}
          </div>
          <Field title="Linked subjects (select all for a multi-subject card)">
            <select
              multiple
              size={6}
              value={ids.map(String)}
              onChange={(e) =>
                setIds(
                  Array.from(e.target.selectedOptions, (o) => Number(o.value)),
                )
              }
            >
              {subjects
                .filter((s) => s.category === category)
                .map((s) => (
                  <option key={s.id} value={s.id}>
                    {s.name} · {s.kind} · #{s.id}
                  </option>
                ))}
            </select>
          </Field>
          <small>
            Leave empty to resolve an unambiguous single name or create it. Add
            individual subjects first for a multi-subject card. Use Ctrl to
            select multiple.
          </small>
          <Field title="Notes">
            <textarea
              maxLength={4096}
              value={notes}
              onChange={(e) => setNotes(e.target.value)}
            />
          </Field>
          <label className="catalogue-check">
            <input
              type="checkbox"
              checked={confirmed}
              onChange={(e) => setConfirmed(e.target.checked)}
            />
            I confirm the exact subject(s), product and parallel identity.
          </label>
          <div className="compact-toolbar">
            <button className="primary" disabled={!confirmed}>
              Save catalogue card
            </button>
            <button type="button" onClick={onClose}>
              Cancel
            </button>
          </div>
        </fieldset>
      </form>
    </DetailDialog>
  );
}

export function SubjectEditor({
  initial,
  onClose,
  onSaved,
}: {
  initial?: Subject;
  onClose: () => void;
  onSaved: () => void;
}) {
  const [category, setCategory] = useState(initial?.category ?? "hockey"),
    [name, setName] = useState(initial?.name ?? ""),
    [kind, setKind] = useState(initial?.kind ?? "person"),
    [aliases, setAliases] = useState(initial?.aliases.join("\n") ?? "");
  const [error, setError] = useState(""),
    [busy, setBusy] = useState(false);
  return (
    <DetailDialog title="Subject and aliases" onClose={onClose}>
      <h2>Subject and aliases</h2>
      <form
        onSubmit={async (e) => {
          e.preventDefault();
          setBusy(true);
          setError("");
          try {
            await invoke("catalogue_save_subject", {
              input: {
                id: initial?.id ?? null,
                category,
                name,
                kind,
                aliases: aliases
                  .split("\n")
                  .map((s) => s.trim())
                  .filter(Boolean),
              },
            });
            onSaved();
          } catch (e) {
            setError(String(e));
          } finally {
            setBusy(false);
          }
        }}
      >
        {error && (
          <p role="alert" className="error">
            {error}
          </p>
        )}
        <fieldset disabled={busy}>
          <div className="compact-form">
            <Field title="Category">
              <input
                required
                disabled={!!initial}
                value={category}
                onChange={(e) => setCategory(e.target.value)}
              />
            </Field>
            <Field title="Display name">
              <input
                required
                value={name}
                onChange={(e) => setName(e.target.value)}
              />
            </Field>
            <Field title="Type">
              <select value={kind} onChange={(e) => setKind(e.target.value)}>
                {["person", "character", "other"].map((k) => (
                  <option key={k}>{k}</option>
                ))}
              </select>
            </Field>
          </div>
          <Field title="Aliases (one per line)">
            <textarea
              value={aliases}
              onChange={(e) => setAliases(e.target.value)}
            />
          </Field>
          <p>
            Shared aliases remain ambiguous. They never automatically merge
            subjects.
          </p>
          <div className="compact-toolbar">
            <button>Save subject</button>
            <button type="button" onClick={onClose}>
              Cancel
            </button>
          </div>
        </fieldset>
      </form>
    </DetailDialog>
  );
}

export function EvidenceEditor({
  cardId,
  onClose,
  onSaved,
}: {
  cardId: number;
  onClose: () => void;
  onSaved: () => void;
}) {
  const [kind, setKind] = useState("confirmed_sale"),
    [provider, setProvider] = useState(""),
    [reference, setReference] = useState("");
  const [amount, setAmount] = useState<number | null>(null),
    [currency, setCurrency] = useState("USD"),
    [date, setDate] = useState(new Date().toISOString().slice(0, 10)),
    [condition, setCondition] = useState(""),
    [company, setCompany] = useState(""),
    [grade, setGrade] = useState(""),
    [notes, setNotes] = useState("");
  const [confirmed, setConfirmed] = useState(false),
    [busy, setBusy] = useState(false),
    [error, setError] = useState("");
  return (
    <DetailDialog title="Record comparison evidence" onClose={onClose}>
      <h2>Record comparison evidence</h2>
      <form
        onSubmit={async (e) => {
          e.preventDefault();
          setBusy(true);
          setError("");
          try {
            await invoke("catalogue_save_evidence", {
              evidence: {
                card_id: cardId,
                kind,
                provider,
                reference,
                amount: amount ?? 0,
                currency,
                occurred_on: date,
                condition,
                grading_company: company,
                grade,
                notes,
                confirmed,
              },
            });
            onSaved();
          } catch (e) {
            setError(String(e));
          } finally {
            setBusy(false);
          }
        }}
      >
        {error && (
          <p className="error" role="alert">
            {error}
          </p>
        )}
        <fieldset disabled={busy}>
          <div className="compact-form">
            <Field title="Evidence type">
              <select value={kind} onChange={(e) => setKind(e.target.value)}>
                <option value="confirmed_sale">Confirmed completed sale</option>
                <option value="reported_sale">Secondary reported sale</option>
                <option value="asking">Asking price</option>
              </select>
            </Field>
            <Field title="Source/provider">
              <input
                required
                value={provider}
                onChange={(e) => setProvider(e.target.value)}
              />
            </Field>
            <Field title="Source reference (clean URL or transaction ID)">
              <input
                required
                value={reference}
                onChange={(e) => setReference(e.target.value)}
              />
            </Field>
            <Field title="Item amount (excluding shipping/tax)">
              <Amount value={amount} onChange={setAmount} />
            </Field>
            <Field title="Currency">
              <select
                value={currency}
                onChange={(e) => setCurrency(e.target.value)}
              >
                <option>USD</option>
                <option>CAD</option>
              </select>
            </Field>
            <Field title={kind === "asking" ? "Observed date" : "Sale date"}>
              <input
                required
                type="date"
                value={date}
                onChange={(e) => setDate(e.target.value)}
              />
            </Field>
            <Field title="Condition">
              <input
                required
                value={condition}
                onChange={(e) => setCondition(e.target.value)}
              />
            </Field>
            <Field title="Grading company (optional)">
              <input
                value={company}
                onChange={(e) => setCompany(e.target.value)}
              />
            </Field>
            <Field title="Grade (optional)">
              <input value={grade} onChange={(e) => setGrade(e.target.value)} />
            </Field>
          </div>
          <Field title="Source notes">
            <textarea
              value={notes}
              onChange={(e) => setNotes(e.target.value)}
            />
          </Field>
          <label className="catalogue-check">
            <input
              type="checkbox"
              checked={confirmed}
              onChange={(e) => setConfirmed(e.target.checked)}
            />
            I verified the exact card, condition, evidence type and amount.
            Unverified reported sales remain secondary evidence.
          </label>
          <div className="compact-toolbar">
            <button disabled={!confirmed}>Save evidence</button>
            <button type="button" onClick={onClose}>
              Cancel
            </button>
          </div>
        </fieldset>
      </form>
    </DetailDialog>
  );
}
