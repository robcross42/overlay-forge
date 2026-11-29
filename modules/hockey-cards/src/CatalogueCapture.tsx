import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { DetailDialog } from "./DetailDialog";
import { CatalogueCardEditor } from "./CatalogueEditors";
import { catalogueName, type CatalogueSnapshot } from "./catalogueDomain";

export function CatalogueCapture({
  account,
  template,
  format,
  item,
  title,
  onClose,
}: {
  account: string;
  template: string;
  format: string;
  item: string;
  title: string;
  onClose: () => void;
}) {
  const [data, setData] = useState<CatalogueSnapshot>(),
    [target, setTarget] = useState(""),
    [confirmed, setConfirmed] = useState(false),
    [creating, setCreating] = useState(false),
    [busy, setBusy] = useState(false),
    [error, setError] = useState(""),
    [saved, setSaved] = useState(false);
  const refresh = async () =>
    setData(await invoke<CatalogueSnapshot>("catalogue_snapshot"));
  useEffect(() => {
    void refresh().catch((e) => setError(String(e)));
  }, []);
  if (creating && data)
    return (
      <CatalogueCardEditor
        subjects={data.subjects}
        onClose={() => setCreating(false)}
        onSaved={(id) => {
          setTarget(String(id));
          setCreating(false);
          setConfirmed(false);
          void refresh().catch((e) => setError(String(e)));
        }}
      />
    );
  return (
    <DetailDialog title="Save result to research catalogue" onClose={onClose}>
      <h2>Save result to research catalogue</h2>
      <p>{title}</p>
      {error && (
        <p className="error" role="alert">
          {error}
        </p>
      )}
      {saved ? (
        <>
          <p role="status">
            Result linked to the catalogue. Its original scan and provenance are
            preserved.
          </p>
          <button onClick={onClose}>Close</button>
        </>
      ) : (
        <form
          onSubmit={async (e) => {
            e.preventDefault();
            setBusy(true);
            setError("");
            try {
              await invoke("catalogue_save_result", {
                input: {
                  account,
                  template,
                  format,
                  item,
                  title,
                  cardId: Number(target),
                  confirmed,
                },
              });
              setSaved(true);
            } catch (e) {
              setError(String(e));
            } finally {
              setBusy(false);
            }
          }}
        >
          <fieldset disabled={busy || !data}>
            <label>
              Exact catalogue card
              <select
                required
                value={target}
                onChange={(e) => {
                  setTarget(e.target.value);
                  setConfirmed(false);
                }}
              >
                <option value="">Select the exact card</option>
                {data?.cards.map((c) => (
                  <option key={c.id} value={c.id}>
                    #{c.id} · {catalogueName(c)}
                  </option>
                ))}
              </select>
            </label>
            <button type="button" onClick={() => setCreating(true)}>
              Add a research-only card
            </button>
            <label className="catalogue-check">
              <input
                type="checkbox"
                checked={confirmed}
                onChange={(e) => setConfirmed(e.target.checked)}
              />
              I checked the exact subject, year, set, parallel and condition.{" "}
              {format === "auction"
                ? "This is an auction bid, not a completed sale."
                : "This is an asking price, not a completed sale."}
            </label>
            <div className="compact-toolbar">
              <button disabled={!confirmed || !target}>Save result link</button>
              <button type="button" onClick={onClose}>
                Cancel
              </button>
            </div>
          </fieldset>
        </form>
      )}
    </DetailDialog>
  );
}
