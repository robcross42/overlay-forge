import { useEffect, useState, type FormEvent } from "react";
import "./physical-inventory.css";

type Identity = { player: string; season: string; setName: string; cardNumber: string; parallel: string };
type Draft = {
  identity: Identity; catalogueId: number | null; serial: number | null; printRun: number | null;
  conditionNotes: string; location: string;
};
type Copy = { id: string; revision: number; draft: Draft };
type Details = { copy: Copy; front: string; back: string };
type Page = { copies: Copy[]; more: boolean };
type Match = { id: number; identity: Identity };
type Catalogue = { available: boolean; matches: Match[] };
type Face = "front" | "back";
type Photos = Partial<Record<Face, string>>;

export type PhysicalCommand =
  | { action: "list"; query: string; offset: number }
  | { action: "catalogue"; query: string }
  | { action: "open"; id: string }
  | { action: "save"; id: string; revision: number; draft: Draft; front?: string; back?: string };

export type PhysicalTransport = <T>(command: PhysicalCommand) => Promise<T>;

const fields: [keyof Identity, string][] = [
  ["player", "Player"], ["season", "Season"], ["setName", "Set"], ["cardNumber", "Card number"], ["parallel", "Parallel"],
];

const blank: Draft = {
  identity: { player: "", season: "", setName: "", cardNumber: "", parallel: "" },
  catalogueId: null, serial: null, printRun: null, conditionNotes: "", location: "",
};

function label(identity: Identity) {
  return [identity.player, identity.season, identity.setName, identity.cardNumber, identity.parallel].filter(Boolean).join(" · ");
}

function message(error: unknown) {
  return error instanceof Error ? error.message : String(error);
}

function readPhoto(file: File): Promise<string> {
  if (file.type && !["image/jpeg", "image/png", "image/webp"].includes(file.type)) {
    return Promise.reject(new Error("Choose a JPEG, PNG or WebP photo."));
  }
  if (file.size > 8 * 1024 * 1024) return Promise.reject(new Error("Choose a photo no larger than 8 MB."));
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result));
    reader.onerror = () => reject(new Error("Could not read this photo."));
    reader.readAsDataURL(file);
  });
}

function jpeg(base64: string) {
  return `data:image/jpeg;base64,${base64}`;
}

export function PhysicalInventory({ transport }: { transport: PhysicalTransport }) {
  const [search, setSearch] = useState("");
  const [offset, setOffset] = useState(0);
  const [page, setPage] = useState<Page>();
  const [editing, setEditing] = useState<{ copy: Copy; photos: Photos }>();
  const [error, setError] = useState("");
  const [status, setStatus] = useState("");
  const [opening, setOpening] = useState(false);

  useEffect(() => {
    if (editing) return;
    let active = true;
    setPage(undefined);
    void transport<Page>({ action: "list", query: search, offset }).then(
      result => { if (active) setPage(result); },
      cause => { if (active) setError(message(cause)); },
    );
    return () => { active = false; };
  }, [transport, search, offset, editing]);

  async function open(id: string) {
    setError("");
    setStatus("");
    setOpening(true);
    try {
      const details = await transport<Details>({ action: "open", id });
      setEditing({ copy: details.copy, photos: { front: jpeg(details.front), back: jpeg(details.back) } });
    } catch (cause) {
      setError(message(cause));
    } finally {
      setOpening(false);
    }
  }

  if (editing) return <PhysicalEditor key={editing.copy.id} transport={transport} {...editing}
    close={saved => { setEditing(undefined); if (saved) { setOffset(0); setStatus("Physical copy saved."); } }} />;

  return <section className="physical-inventory" aria-label="Physical Inventory">
    <header>
      <h2>Physical Inventory</h2>
      <button type="button" disabled={opening} onClick={() => {
        setError("");
        setStatus("");
        setEditing({ copy: { id: crypto.randomUUID(), revision: 0, draft: blank }, photos: {} });
      }}>Add Card</button>
    </header>
    <label>Search physical copies
      <input value={search} maxLength={240} onChange={event => {
        setSearch(event.target.value);
        setOffset(0);
        setError("");
      }} />
    </label>
    {error && <p role="alert">{error}</p>}
    {status && <p role="status">{status}</p>}
    {!page && !error && <p>Loading physical copies…</p>}
    {page && !page.copies.length && <p>No physical copies found.</p>}
    {page?.copies.length ? <ul className="physical-inventory-list">{page.copies.map(copy =>
      <li key={copy.id}>
        <div>
          <strong>{label(copy.draft.identity)}</strong>
          <p>Copy {copy.id.slice(0, 8)}
            {copy.draft.serial === null ? "" : ` · Serial ${copy.draft.serial}${copy.draft.printRun === null ? "" : `/${copy.draft.printRun}`}`}
            {copy.draft.location ? ` · ${copy.draft.location}` : ""}
          </p>
        </div>
        <button type="button" disabled={opening} onClick={() => void open(copy.id)}
          aria-label={`Open ${copy.draft.identity.player}, copy ${copy.id.slice(0, 8)}`}>Open</button>
      </li>)}</ul> : null}
    {(offset > 0 || page?.more) && <div className="physical-inventory-actions">
      <button type="button" disabled={opening || offset === 0} onClick={() => setOffset(offset - 50)}>Previous</button>
      <button type="button" disabled={opening || !page?.more} onClick={() => setOffset(offset + 50)}>Next</button>
    </div>}
  </section>;
}

function PhysicalEditor({ transport, copy, photos, close }: {
  transport: PhysicalTransport; copy: Copy; photos: Photos; close: (saved: boolean) => void;
}) {
  const [draft, setDraft] = useState(copy.draft);
  const [replacements, setReplacements] = useState<Photos>({});
  const [query, setQuery] = useState("");
  const [catalogue, setCatalogue] = useState<Catalogue>();
  const [showSearch, setShowSearch] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  function update<K extends keyof Draft>(field: K, value: Draft[K]) {
    setDraft(current => ({ ...current, [field]: value }));
  }

  async function findMatches() {
    setShowSearch(true);
    setBusy(true);
    setError("");
    setCatalogue(undefined);
    try {
      setCatalogue(await transport<Catalogue>({ action: "catalogue", query }));
    } catch (cause) {
      setError(message(cause));
    } finally {
      setBusy(false);
    }
  }

  async function choose(face: Face, file: File) {
    setBusy(true);
    setError("");
    try {
      const data = await readPhoto(file);
      setReplacements(current => ({ ...current, [face]: data }));
    } catch (cause) {
      setError(message(cause));
    } finally {
      setBusy(false);
    }
  }

  async function save(event: FormEvent) {
    event.preventDefault();
    if (busy) return;
    setBusy(true);
    setError("");
    const encoded = (face: Face) => replacements[face]?.split(",", 2)[1];
    try {
      await transport<Copy>({ action: "save", id: copy.id, revision: copy.revision, draft,
        front: encoded("front"), back: encoded("back") });
      close(true);
    } catch (cause) {
      setError(message(cause));
      setBusy(false);
    }
  }

  return <form className="physical-inventory" onSubmit={event => void save(event)}>
    <h2>{copy.revision ? "Edit Physical Copy" : "Add Physical Card"}</h2>
    <fieldset disabled={busy}>
      <legend>Card identity</legend>
      <div className="physical-inventory-actions">
        <label>Catalogue search
          <input value={query} maxLength={240} onChange={event => setQuery(event.target.value)}
            onKeyDown={event => { if (event.key === "Enter") { event.preventDefault(); void findMatches(); } }} />
        </label>
        <button type="button" onClick={() => void findMatches()}>Find catalogue match</button>
      </div>
      {showSearch && catalogue && (!catalogue.available ? <p>No catalogue is configured. Enter the card details below.</p>
        : catalogue.matches.length ? <ul className="physical-inventory-list">{catalogue.matches.map(match => <li key={match.id}>
          <button type="button" onClick={() => {
            setDraft(current => ({ ...current, identity: match.identity, catalogueId: match.id }));
            setShowSearch(false);
          }}>{label(match.identity)}</button>
        </li>)}</ul> : <p>No catalogue matches. Try another search or enter the card details below.</p>)}
      {draft.catalogueId !== null && <div className="physical-inventory-actions">
        <p>Linked to catalogue card {draft.catalogueId}.</p>
        <button type="button" onClick={() => update("catalogueId", null)}>Enter details manually</button>
      </div>}
      <div className="physical-inventory-fields">
        {fields.map(([field, title]) => <label key={field}>{title}
          <input value={draft.identity[field]} required={field === "player"} maxLength={240}
            readOnly={draft.catalogueId !== null}
            onChange={event => update("identity", { ...draft.identity, [field]: event.target.value })} />
        </label>)}
      </div>
    </fieldset>
    <fieldset disabled={busy}>
      <legend>Copy details</legend>
      <div className="physical-inventory-fields">
        <label>Serial number<input type="number" min={1} max={4294967295} value={draft.serial ?? ""}
          onChange={event => update("serial", event.target.value ? Number(event.target.value) : null)} /></label>
        <label>Print run<input type="number" min={1} max={4294967295} value={draft.printRun ?? ""}
          onChange={event => update("printRun", event.target.value ? Number(event.target.value) : null)} /></label>
        <label>Box location<input value={draft.location} maxLength={240}
          onChange={event => update("location", event.target.value)} /></label>
        <label>Condition notes<textarea value={draft.conditionNotes} maxLength={4096}
          onChange={event => update("conditionNotes", event.target.value)} /></label>
      </div>
    </fieldset>
    <fieldset disabled={busy}>
      <legend>Card photos</legend>
      <p>Choose one JPEG, PNG or WebP image per side, up to 8 MB each.</p>
      <div className="physical-inventory-fields">
        {(["front", "back"] as const).map(face => {
          const preview = replacements[face] ?? photos[face];
          return <div key={face}>
            <label>{face === "front" ? "Front photo" : "Back photo"}
              <input type="file" accept="image/jpeg,image/png,image/webp" onChange={event => {
                const file = event.target.files?.[0];
                if (file) void choose(face, file);
                event.target.value = "";
              }} />
            </label>
            {preview && <img src={preview} alt={face === "front" ? "Front of card" : "Back of card"} />}
          </div>;
        })}
      </div>
    </fieldset>
    {error && <p role="alert">{error}</p>}
    <div className="physical-inventory-actions">
      <button type="submit" disabled={busy || !(replacements.front ?? photos.front) || !(replacements.back ?? photos.back)}>Save Card</button>
      <button type="button" disabled={busy} onClick={() => close(false)}>Cancel</button>
    </div>
  </form>;
}
