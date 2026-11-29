import { useEffect, useRef, useState, type ReactNode } from "react";
import { DetailDialog } from "./DetailDialog";
import { invoke } from "@tauri-apps/api/core";
import { money, cents } from "./domain";
import {
  type Holding,
  type Activity,
  holdingInput,
  eventInput,
  holdingName,
  platform,
} from "./resaleDomain";
export function Field({
  title,
  children,
}: {
  title: string;
  children: ReactNode;
}) {
  return (
    <label>
      {title}
      {children}
    </label>
  );
}
export function Select({
  value,
  onChange,
  options,
  disabled = false,
}: {
  value: string;
  onChange: (v: string) => void;
  options: string[];
  disabled?: boolean;
}) {
  return (
    <select
      value={value}
      disabled={disabled}
      onChange={(e) => onChange(e.target.value)}
    >
      {options.map((v) => (
        <option key={v} value={v}>
          {v === "comc" || v === "authority"
            ? platform(v)
            : v.replaceAll("_", " ")}
        </option>
      ))}
    </select>
  );
}
export function Amount({
  value,
  onChange,
}: {
  value: number | null;
  onChange: (v: number | null) => void;
}) {
  const [draft, setDraft] = useState(
    value === null ? "" : (value / 100).toFixed(2),
  );
  const emitted = useRef(value);
  useEffect(() => {
    if (value !== emitted.current) {
      emitted.current = value;
      setDraft(value === null ? "" : (value / 100).toFixed(2));
    }
  }, [value]);
  return (
    <input
      inputMode="decimal"
      value={draft}
      onChange={(e) => {
        const raw = e.target.value;
        setDraft(raw);
        try {
          const v = raw === "" ? null : cents(raw);
          e.target.setCustomValidity("");
          emitted.current = v;
          onChange(v);
        } catch {
          e.target.setCustomValidity(
            "Enter a nonnegative amount with up to two decimal places.",
          );
        }
      }}
    />
  );
}
export function HoldingEditor({
  initial,
  onSave,
  onClose,
  busy,
  error,
}: {
  initial: Holding;
  onSave: (h: Holding) => Promise<void>;
  onClose: () => void;
  busy: boolean;
  error: string;
}) {
  const [h, set] = useState(holdingInput(initial));
  const change = <K extends keyof Holding>(k: K, v: Holding[K]) =>
    set((p) => ({ ...p, [k]: v }));
  const cardText = [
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
  return (
    <DetailDialog
      title={h.id ? "Edit holding" : "Add holding"}
      onClose={onClose}
    >
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void onSave(h);
        }}
      >
        <div className="compact-toolbar">
          <h2>{h.id ? "Edit holding" : "Add holding"}</h2>
          <button type="button" onClick={onClose}>
            Close
          </button>
        </div>
        {error && (
          <p className="error" role="alert">
            {error}
          </p>
        )}
        <fieldset disabled={busy}>
          <div className="fields">
            <Field title="Marketplace">
              <Select
                value={h.marketplace}
                disabled={h.id !== null}
                options={["comc", "authority"]}
                onChange={(v) => change("marketplace", v)}
              />
            </Field>
            <Field title="Marketplace item ID (blank generates a local ID)">
              <input
                disabled={h.id !== null && !h.item_id.startsWith("local-")}
                required={h.id !== null}
                value={h.item_id}
                onChange={(e) => change("item_id", e.target.value)}
              />
            </Field>
            {cardText.map((k) => (
              <Field key={k} title={k.replaceAll("_", " ")}>
                <input
                  required={[
                    "player",
                    "season",
                    "set_name",
                    "card_number",
                  ].includes(k)}
                  value={h.card[k]}
                  onChange={(e) =>
                    change("card", { ...h.card, [k]: e.target.value })
                  }
                />
              </Field>
            ))}
            <Field title="Print run denominator">
              <input
                type="number"
                min="1"
                value={h.card.print_run ?? ""}
                onChange={(e) =>
                  change("card", {
                    ...h.card,
                    print_run: e.target.value ? Number(e.target.value) : null,
                  })
                }
              />
            </Field>
            <Field title="Serial numerator">
              <input
                type="number"
                min="1"
                value={h.serial ?? ""}
                onChange={(e) =>
                  change(
                    "serial",
                    e.target.value ? Number(e.target.value) : null,
                  )
                }
              />
            </Field>
            <Field title="Available quantity">
              <input
                type="number"
                min="0"
                max="100000"
                required
                value={h.quantity}
                onChange={(e) => change("quantity", Number(e.target.value))}
              />
            </Field>
            {(["condition", "grading_company", "grade", "url"] as const).map(
              (k) => (
                <Field key={k} title={k.replaceAll("_", " ")}>
                  <input
                    type={k === "url" ? "url" : "text"}
                    value={h[k]}
                    onChange={(e) => change(k, e.target.value)}
                  />
                </Field>
              ),
            )}
            <Field title="Listing status">
              <Select
                value={h.listing_status}
                options={["unknown", "unlisted", "listed"]}
                onChange={(v) => change("listing_status", v)}
              />
            </Field>
            <Field title="Asking price per copy">
              <Amount
                value={h.asking_amount}
                onChange={(v) => change("asking_amount", v)}
              />
            </Field>
            <Field title="Asking currency">
              <Select
                value={h.currency}
                options={["USD", "CAD"]}
                onChange={(v) => change("currency", v)}
              />
            </Field>
          </div>
          <div className="compact-toolbar">
            {(
              ["rookie", "autograph", "memorabilia", "patch", "insert"] as const
            ).map((k) => (
              <label key={k}>
                <input
                  type="checkbox"
                  checked={h.card[k]}
                  onChange={(e) =>
                    change("card", { ...h.card, [k]: e.target.checked })
                  }
                />
                {k}
              </label>
            ))}
          </div>
          <h3>Acquisition · optional</h3>
          <Field title="Acquisition source">
            <input
              value={h.acquisition_source}
              onChange={(e) => change("acquisition_source", e.target.value)}
            />
          </Field>
          <div className="fields">
            <Field title="Purpose">
              <Select
                value={h.acquisition_kind}
                options={["existing_collection", "resale_purchase"]}
                onChange={(v) => change("acquisition_kind", v)}
              />
            </Field>
            <Field title="Acquired on">
              <input
                type="date"
                value={h.acquired_on}
                onChange={(e) => change("acquired_on", e.target.value)}
              />
            </Field>
            <Field title="Cost per copy (blank means unknown)">
              <Amount
                value={h.acquisition_unit_cost}
                onChange={(v) => change("acquisition_unit_cost", v)}
              />
            </Field>
            <Field title="Cost currency">
              <Select
                value={h.acquisition_currency}
                options={["USD", "CAD"]}
                onChange={(v) => change("acquisition_currency", v)}
              />
            </Field>
            <Field title="Purchase / box group">
              <input
                value={h.purchase_group}
                onChange={(e) => change("purchase_group", e.target.value)}
              />
            </Field>
          </div>
          <Field title="Notes">
            <textarea
              value={h.notes}
              onChange={(e) => change("notes", e.target.value)}
            />
          </Field>
          <button className="primary">Save holding</button>
        </fieldset>
      </form>
    </DetailDialog>
  );
}
export function ActivityEditor({
  initial,
  holdings,
  onSave,
  onClose,
  busy,
  error,
}: {
  initial: Activity;
  holdings: Holding[];
  onSave: (e: Activity) => Promise<void>;
  onClose: () => void;
  busy: boolean;
  error: string;
}) {
  const [v, set] = useState(eventInput(initial));
  const [past, setPast] = useState<{ data: unknown; recorded_at: string }[]>(
    [],
  );
  const [historyError, setHistoryError] = useState("");
  useEffect(() => {
    if (initial.id)
      void invoke<{ data: unknown; recorded_at: string }[]>(
        "resale_activity_history",
        { id: initial.id },
      )
        .then(setPast)
        .catch((e) => setHistoryError(String(e)));
  }, [initial.id]);
  const change = <K extends keyof Activity>(k: K, value: Activity[K]) =>
    set((p) => ({ ...p, [k]: value }));
  const statuses: Record<string, string[]> = {
    listing: ["listed", "unlisted", "ended"],
    offer: ["pending", "accepted", "declined", "expired"],
    sale: ["completed", "void"],
    withdrawal: ["requested", "received", "cancelled"],
    balance: ["observed"],
  };
  const holdingEvent = ["listing", "offer", "sale"].includes(v.kind);
  return (
    <DetailDialog title={`Record ${v.kind}`} onClose={onClose}>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void onSave(v);
        }}
      >
        <div className="compact-toolbar">
          <h2>
            {v.id ? "Correct" : "Record"} {v.kind}
          </h2>
          <button type="button" onClick={onClose}>
            Close
          </button>
        </div>
        {error && (
          <p className="error" role="alert">
            {error}
          </p>
        )}
        <fieldset disabled={busy}>
          <div className="fields">
            <Field title="Marketplace">
              <Select
                value={v.marketplace}
                disabled={holdingEvent || v.id !== null}
                options={["comc", "authority"]}
                onChange={(value) => change("marketplace", value)}
              />
            </Field>
            {holdingEvent && (
              <Field title="Holding">
                <select
                  required
                  disabled={v.id !== null}
                  value={v.holding_id ?? ""}
                  onChange={(e) => {
                    const h = holdings.find(
                      (h) => h.id === Number(e.target.value),
                    );
                    if (h)
                      set((p) => ({
                        ...p,
                        holding_id: h.id,
                        marketplace: h.marketplace,
                        currency: h.currency,
                      }));
                  }}
                >
                  <option value="">Choose holding</option>
                  {holdings.map((h) => (
                    <option key={h.id} value={h.id ?? ""}>
                      {platform(h.marketplace)} · {holdingName(h)} · {h.item_id}
                    </option>
                  ))}
                </select>
              </Field>
            )}
            <Field title={v.kind === "balance" ? "Balance as of" : "Date"}>
              <input
                required
                type="date"
                value={v.occurred_on}
                onChange={(e) => change("occurred_on", e.target.value)}
              />
            </Field>
            <Field title="Status">
              <Select
                value={v.status}
                options={statuses[v.kind]}
                onChange={(value) => change("status", value)}
              />
            </Field>
            <Field title="Marketplace reference / transaction ID">
              <input
                value={v.reference}
                onChange={(e) => change("reference", e.target.value)}
              />
            </Field>
            <Field
              title={
                v.kind === "balance"
                  ? "Observed total balance"
                  : v.kind === "listing"
                    ? "Asking price per copy"
                    : v.kind === "sale"
                      ? "Gross sale amount, whole quantity"
                      : "Amount"
              }
            >
              <Amount
                value={v.amount}
                onChange={(value) => change("amount", value)}
              />
            </Field>
            <Field title="Currency">
              <Select
                value={v.currency}
                options={["USD", "CAD"]}
                onChange={(value) => change("currency", value)}
              />
            </Field>
            {v.kind === "sale" && (
              <Field title="Quantity sold">
                <input
                  type="number"
                  min="1"
                  required
                  value={v.quantity}
                  onChange={(e) => change("quantity", Number(e.target.value))}
                />
              </Field>
            )}
          </div>
          {v.kind === "sale" && (
            <p>
              This records your own sale and reduces available inventory.
              Comparable market sales belong under Research.
            </p>
          )}
          {["sale", "withdrawal"].includes(v.kind) && (
            <>
              <h3>Charges · {v.currency}</h3>
              {v.charges.map((c, i) => (
                <div className="compact-toolbar" key={i}>
                  <input
                    required
                    aria-label="Charge name"
                    placeholder="Charge name"
                    value={c.label}
                    onChange={(e) =>
                      change(
                        "charges",
                        v.charges.map((old, j) =>
                          j === i ? { ...old, label: e.target.value } : old,
                        ),
                      )
                    }
                  />
                  <Amount
                    value={c.amount}
                    onChange={(n) =>
                      change(
                        "charges",
                        v.charges.map((old, j) =>
                          j === i ? { ...old, amount: n ?? 0 } : old,
                        ),
                      )
                    }
                  />
                  <button
                    type="button"
                    onClick={() =>
                      change(
                        "charges",
                        v.charges.filter((_, j) => j !== i),
                      )
                    }
                  >
                    Remove
                  </button>
                </div>
              ))}
              <button
                type="button"
                onClick={() =>
                  change("charges", [...v.charges, { label: "", amount: 0 }])
                }
              >
                Add charge
              </button>
              <p>
                Net{" "}
                {v.kind === "sale" ? "sale proceeds" : "requested withdrawal"}:{" "}
                {money(
                  v.amount === null
                    ? null
                    : v.amount -
                        v.charges.reduce((sum, c) => sum + c.amount, 0),
                  v.currency,
                )}
              </p>
            </>
          )}
          {v.kind === "withdrawal" && v.status === "received" && (
            <div className="fields">
              <Field title="Received on">
                <input
                  required
                  type="date"
                  value={v.received_on}
                  onChange={(e) => change("received_on", e.target.value)}
                />
              </Field>
              <Field title="Actual amount received">
                <Amount
                  value={v.received_amount}
                  onChange={(value) => change("received_amount", value)}
                />
              </Field>
              <Field title="Received currency">
                <Select
                  value={v.received_currency}
                  options={["CAD", "USD"]}
                  onChange={(value) => change("received_currency", value)}
                />
              </Field>
            </div>
          )}
          {v.kind === "balance" && (
            <>
              <p>
                Manual observation only. Sales and withdrawals do not
                automatically recalculate this balance.
              </p>
              <div className="fields">
                <Field title="Available marketplace credit">
                  <Amount
                    value={v.balance_available}
                    onChange={(value) => change("balance_available", value)}
                  />
                </Field>
                <Field title="Withdrawable funds">
                  <Amount
                    value={v.balance_withdrawable}
                    onChange={(value) => change("balance_withdrawable", value)}
                  />
                </Field>
              </div>
              {v.marketplace === "authority" && (
                <>
                  <h3>Withdrawal restriction</h3>
                  <p>
                    Reported wait: 45 days. Availability remains unknown until
                    the applicable rule and start date are confirmed.
                  </p>
                  <label>
                    <input
                      type="checkbox"
                      checked={v.hold_verified}
                      onChange={(e) =>
                        change("hold_verified", e.target.checked)
                      }
                    />
                    I verified this hold rule and its applicability to these
                    funds.
                  </label>
                  <div className="fields">
                    <Field title="Hold start">
                      <input
                        type="date"
                        value={v.hold_start}
                        onChange={(e) => change("hold_start", e.target.value)}
                      />
                    </Field>
                    <Field title="Calendar days">
                      <input
                        type="number"
                        min="0"
                        max="3650"
                        value={v.hold_days ?? ""}
                        onChange={(e) =>
                          change(
                            "hold_days",
                            e.target.value ? Number(e.target.value) : null,
                          )
                        }
                      />
                    </Field>
                  </div>
                  <Field title="Applicable rule and source">
                    <textarea
                      value={v.hold_rule}
                      onChange={(e) => change("hold_rule", e.target.value)}
                    />
                  </Field>
                </>
              )}
            </>
          )}
          {["sale", "withdrawal"].includes(v.kind) && (
            <details>
              <summary>Optional CAD conversion</summary>
              <div className="fields">
                <Field title="CAD per unit of original currency">
                  <input
                    type="number"
                    min="0.000001"
                    step="any"
                    value={v.cad_rate ?? ""}
                    onChange={(e) =>
                      change(
                        "cad_rate",
                        e.target.value ? Number(e.target.value) : null,
                      )
                    }
                  />
                </Field>
                <Field title="Rate date">
                  <input
                    type="date"
                    value={v.rate_on}
                    onChange={(e) => change("rate_on", e.target.value)}
                  />
                </Field>
                <Field title="Actual CAD amount (overrides estimate)">
                  <Amount
                    value={v.actual_cad}
                    onChange={(value) => change("actual_cad", value)}
                  />
                </Field>
              </div>
              <p>
                Record the rate source in notes. Actual CAD receipts on a
                received withdrawal override its estimate.
              </p>
            </details>
          )}
          <Field title="Notes / source">
            <textarea
              value={v.notes}
              onChange={(e) => change("notes", e.target.value)}
            />
          </Field>
          <button className="primary">Save {v.kind}</button>
          {historyError && <p className="error">{historyError}</p>}
          {past.length > 0 && (
            <details>
              <summary>Saved corrections</summary>
              {past.map((p, i) => (
                <div className="history" key={i}>
                  <strong>{p.recorded_at}</strong>
                  <pre>{JSON.stringify(p.data, null, 2)}</pre>
                </div>
              ))}
            </details>
          )}
        </fieldset>
      </form>
    </DetailDialog>
  );
}
