import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { DetailDialog } from "./DetailDialog";
import { Field, Select } from "./ResaleEditors";
import {
  importFields,
  holdingName,
  type ImportRequest,
  type Preview,
} from "./resaleDomain";
export function InventoryImport({
  onClose,
  onCommit,
  busy,
  run,
  error,
}: {
  onClose: () => void;
  onCommit: () => Promise<void>;
  busy: boolean;
  error: string;
  run: (fn: () => Promise<void>) => Promise<void>;
}) {
  const [request, set] = useState<ImportRequest>({
    text: "",
    marketplace: "comc",
    complete: false,
    mapping: {},
  });
  const [preview, setPreview] = useState<Preview>();
  const [headers, setHeaders] = useState<string[]>([]);
  const change = (next: ImportRequest) => {
    set(next);
    setPreview(undefined);
  };
  const download = () => {
    const url = URL.createObjectURL(
      new Blob([importFields.join(",") + "\r\n"], {
        type: "text/csv;charset=utf-8",
      }),
    );
    const a = document.createElement("a");
    a.href = url;
    a.download = "marketplace-inventory-template.csv";
    a.click();
    URL.revokeObjectURL(url);
  };
  return (
    <DetailDialog title="Import inventory" onClose={onClose}>
      <div className="compact-toolbar">
        <h2>Import inventory</h2>
        <button onClick={onClose}>Close</button>
      </div>
      {error && (
        <p className="error" role="alert">
          {error}
        </p>
      )}
      <fieldset disabled={busy}>
        <button onClick={download}>Download CSV template</button>
        <p>
          Generic CSV with stable item IDs. Money columns use decimal amounts,
          not cents. Blank fields preserve existing values. No native
          marketplace export format is assumed.
        </p>
        <Field title="Import marketplace">
          <Select
            value={request.marketplace}
            options={["comc", "authority"]}
            onChange={(v) => change({ ...request, marketplace: v })}
          />
        </Field>
        <label>
          <input
            type="checkbox"
            checked={request.complete}
            onChange={(e) => change({ ...request, complete: e.target.checked })}
          />
          This is the complete inventory for this marketplace. Flag omitted
          holdings for review.
        </label>
        <Field title="CSV file">
          <input
            type="file"
            accept=".csv,text/csv"
            onChange={(e) => {
              const file = e.target.files?.[0];
              if (file)
                void run(async () => {
                  if (file.size > 5_000_000)
                    throw new Error("File exceeds 5 MB.");
                  change({ ...request, text: await file.text() });
                  setHeaders([]);
                });
            }}
          />
        </Field>
        <Field title="Or paste CSV">
          <textarea
            rows={7}
            value={request.text}
            onChange={(e) => {
              change({ ...request, text: e.target.value });
              setHeaders([]);
            }}
          />
        </Field>
        {headers.length > 0 && (
          <details>
            <summary>Column mapping</summary>
            <div className="fields">
              {importFields.map((f) => (
                <Field key={f} title={f}>
                  <select
                    value={request.mapping[f] ?? (headers.includes(f) ? f : "")}
                    onChange={(e) => {
                      const mapping = { ...request.mapping };
                      if (e.target.value) mapping[f] = e.target.value;
                      else delete mapping[f];
                      change({ ...request, mapping });
                    }}
                  >
                    <option value="">Default field name / absent</option>
                    {headers.map((h) => (
                      <option key={h} value={h}>
                        {h}
                      </option>
                    ))}
                  </select>
                </Field>
              ))}
            </div>
          </details>
        )}
        <button
          disabled={!request.text.trim()}
          onClick={() =>
            void run(async () => {
              const v = await invoke<Preview>("resale_import_preview", {
                request,
              });
              setPreview(v);
              setHeaders(v.headers);
            })
          }
        >
          Preview import
        </button>
        {preview && (
          <>
            <p>
              {preview.new} new · {preview.changed} changed ·{" "}
              {preview.unchanged} unchanged · {preview.missing.length} missing
              for review
            </p>
            {preview.errors.map((e) => (
              <p className="error" key={e.row}>
                Row {e.row}: {e.message}
              </p>
            ))}
            <div className="resale-preview">
              <table className="dense-table">
                <thead>
                  <tr>
                    <th>Row</th>
                    <th>Item</th>
                    <th>Card</th>
                    <th>Result</th>
                  </tr>
                </thead>
                <tbody>
                  {preview.candidates.map((c) => (
                    <tr key={c.meta.row}>
                      <td>{c.meta.row}</td>
                      <td>{c.holding.item_id}</td>
                      <td>{holdingName(c.holding)}</td>
                      <td>{c.meta.status}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
            <button
              className="primary"
              disabled={preview.errors.length > 0}
              onClick={() =>
                void run(async () => {
                  await invoke("resale_import_commit", {
                    request,
                    fingerprint: preview.fingerprint,
                  });
                  await onCommit();
                })
              }
            >
              Confirm and commit import
            </button>
          </>
        )}
      </fieldset>
    </DetailDialog>
  );
}
