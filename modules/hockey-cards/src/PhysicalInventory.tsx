import { useEffect, useState } from "react";
import type { FormEvent } from "react";
import "./physical-inventory.css";

type Card = { catalogId: string; title: string; sourceUrl: string };
type Sale = { soldOn: string; minPriceCents: number; maxPriceCents: number };
type PhysicalCopy = { id: number; card: Card; checkedAt?: string; sale?: Sale };
type Page = { copies: PhysicalCopy[]; hasMore: boolean };
type Identification = { text: string; matches: Card[]; warning?: string };
type PriceStatus = { running: boolean; checked: number; total: number; error?: string };
type Request =
  | { action: "list"; page: number }
  | { action: "image"; id: number }
  | { action: "identify"; image: string }
  | { action: "search"; query: string }
  | { action: "save"; image: string; catalogId: string };

export type PhysicalInventoryTransport = {
  request<T>(request: Request): Promise<T>;
  startPrices?: () => Promise<PriceStatus>;
  priceStatus: () => Promise<PriceStatus>;
};

const imageUrl = (value: string) => "data:image/jpeg;base64," + value;
const dollars = new Intl.NumberFormat("en-US", { style: "currency", currency: "USD" });

function errorMessage(cause: unknown) {
  return cause instanceof Error ? cause.message : typeof cause === "string" ? cause : "The request failed.";
}

async function screenshot(file: File) {
  if (!["image/jpeg", "image/png", "image/webp"].includes(file.type) || file.size > 25 * 1024 * 1024) {
    throw new Error("Choose a JPEG, PNG or WebP screenshot under 25 MiB.");
  }
  const bitmap = await createImageBitmap(file);
  try {
    const scale = Math.min(1, 1600 / Math.max(bitmap.width, bitmap.height));
    const canvas = document.createElement("canvas");
    canvas.width = Math.max(1, Math.round(bitmap.width * scale));
    canvas.height = Math.max(1, Math.round(bitmap.height * scale));
    const context = canvas.getContext("2d", { alpha: false });
    if (!context) throw new Error("Could not prepare the screenshot.");
    context.fillStyle = "#fff";
    context.fillRect(0, 0, canvas.width, canvas.height);
    context.drawImage(bitmap, 0, 0, canvas.width, canvas.height);
    const data = canvas.toDataURL("image/jpeg", 0.85).split(",", 2)[1];
    if (!data || data.length > 1_398_104) throw new Error("Crop the screenshot around the card and try again.");
    return data;
  } finally {
    bitmap.close();
  }
}

function description(card: Card) {
  const segments = new URL(card.sourceUrl).pathname.split("/");
  return segments.slice(3, 7).map(value => value.replace(/_/g, " ")).join(" · ");
}

function price(copy: PhysicalCopy) {
  if (!copy.checkedAt) return "Price not scanned";
  if (!copy.sale) return "No raw sales observed on the newest page";
  const { minPriceCents, maxPriceCents, soldOn } = copy.sale;
  const minimum = dollars.format(minPriceCents / 100);
  const range = minPriceCents === maxPriceCents ? minimum : minimum + "–" + dollars.format(maxPriceCents / 100);
  return range + " USD · raw sales observed " + soldOn;
}

export function PhysicalInventory({ transport }: { transport: PhysicalInventoryTransport }) {
  const [page, setPage] = useState(0);
  const [data, setData] = useState<Page>();
  const [revision, setRevision] = useState(0);
  const [image, setImage] = useState("");
  const [preview, setPreview] = useState<{ copy: PhysicalCopy; image: string }>();
  const [matches, setMatches] = useState<Card[]>([]);
  const [selected, setSelected] = useState("");
  const [detected, setDetected] = useState("");
  const [query, setQuery] = useState("");
  const [busy, setBusy] = useState(false);
  const [starting, setStarting] = useState(false);
  const [warning, setWarning] = useState("");
  const [error, setError] = useState("");
  const [status, setStatus] = useState<PriceStatus>();

  useEffect(() => {
    let active = true;
    void transport.request<Page>({ action: "list", page }).then(result => {
      if (active) setData(result);
    }, cause => { if (active) setError(errorMessage(cause)); });
    return () => { active = false; };
  }, [transport, page, revision]);

  useEffect(() => {
    if (!transport.startPrices) return;
    let active = true;
    let timer: number | undefined;
    async function poll(initial = false) {
      try {
        const result = await transport.priceStatus();
        if (!active) return;
        setStatus(result);
        if (result.running) timer = window.setTimeout(() => void poll(), 1500);
        else if (!initial) setRevision(value => value + 1);
      } catch (cause) {
        if (active && !initial) {
          setStatus(undefined);
          setError(errorMessage(cause));
        }
      }
    }
    if (!starting) void poll(!status?.running);
    return () => { active = false; window.clearTimeout(timer); };
  }, [transport, starting, status?.running]);

  async function upload(file: File) {
    setBusy(true);
    setError("");
    setWarning("");
    setImage("");
    setSelected("");
    setMatches([]);
    setDetected("");
    setQuery("");
    try {
      const prepared = await screenshot(file);
      setImage(prepared);
      const result = await transport.request<Identification>({ action: "identify", image: prepared });
      setMatches(result.matches);
      setDetected(result.text);
      setWarning(result.warning ?? (result.matches.length ? "" : "No catalogue match found. Try a player, set, card number or parallel."));
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setBusy(false);
    }
  }

  async function find(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setError("");
    setSelected("");
    try {
      const results = await transport.request<Card[]>({ action: "search", query: query.trim() });
      setMatches(results);
      setWarning(results.length ? "" : "No matching cards in the saved catalogue.");
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setBusy(false);
    }
  }

  async function save() {
    setBusy(true);
    setError("");
    try {
      await transport.request<number>({ action: "save", catalogId: selected, image });
      setImage("");
      setMatches([]);
      setSelected("");
      setWarning("");
      setPage(0);
      setRevision(value => value + 1);
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setBusy(false);
    }
  }

  async function startPrices() {
    if (!transport.startPrices) return;
    setStarting(true);
    setError("");
    try {
      setStatus(await transport.startPrices());
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setStarting(false);
    }
  }

  async function show(copy: PhysicalCopy) {
    setError("");
    try {
      const savedImage = await transport.request<string>({ action: "image", id: copy.id });
      setPreview({ copy, image: savedImage });
    } catch (cause) {
      setError(errorMessage(cause));
    }
  }

  return <div className="physical-inventory">
    <h2>Physical Inventory</h2>
    <div className="physical-actions">
      <label className="physical-upload">Upload Screenshot
        <input type="file" accept="image/jpeg,image/png,image/webp" disabled={busy} onChange={event => {
          const file = event.currentTarget.files?.[0];
          event.currentTarget.value = "";
          if (file) void upload(file);
        }} />
      </label>
      <button type="button" disabled={!transport.startPrices || starting || status?.running || !data?.copies.length}
        onClick={() => void startPrices()}>Scan COMC Prices</button>
    </div>
    {!transport.startPrices && <p>COMC pricing requires the Ubuntu desktop.</p>}
    {status && status.total > 0 && <p role="status">
      {status.running ? "Checking" : "Checked"} {status.checked} of {status.total} catalogue variants.
    </p>}
    {status?.error && <p role="alert">{status.error}</p>}
    {error && <p role="alert">{error}</p>}
    {busy && <p role="status">Working on screenshot…</p>}
    {image && <div className="physical-intake">
      <img src={imageUrl(image)} alt="Screenshot to identify" />
      <div>
        <h3>Confirm the catalogue variant</h3>
        {detected && <p>Detected text · {detected}</p>}
        {warning && <p role="status">{warning}</p>}
        <form className="physical-actions" onSubmit={find}>
          <input aria-label="Catalogue search" placeholder="Player, card number, parallel" value={query}
            onChange={event => setQuery(event.target.value)} disabled={busy} />
          <button disabled={busy || !query.trim()}>Search Catalogue</button>
        </form>
        {matches.length > 0 && <fieldset disabled={busy}>
          <legend>Catalogue matches</legend>
          {matches.map(card => <label className="physical-match" key={card.catalogId}>
            <input type="radio" name="physical-card-match" checked={selected === card.catalogId}
              onChange={() => setSelected(card.catalogId)} />
            <span>{card.title}<small>{description(card)} · #{card.catalogId}</small></span>
          </label>)}
        </fieldset>}
        <div className="physical-actions">
          <button type="button" disabled={busy || !selected} onClick={() => void save()}>Save Copy</button>
          <button type="button" disabled={busy} onClick={() => setImage("")}>Cancel</button>
        </div>
      </div>
    </div>}
    {preview && <div className="physical-preview">
      <img src={imageUrl(preview.image)} alt={preview.copy.card.title} />
      <button type="button" onClick={() => setPreview(undefined)}>Close Screenshot</button>
    </div>}
    {data?.copies.length === 0 && <p>No physical cards saved.</p>}
    {Boolean(data?.copies.length) && <ul className="physical-list">
      {data?.copies.map(copy => <li key={copy.id}>
        <div><strong>{copy.card.title}</strong><small>{description(copy.card)} · Copy #{copy.id}</small></div>
        <span>{price(copy)}</span>
        <button type="button" onClick={() => void show(copy)}>View Screenshot</button>
      </li>)}
    </ul>}
    {(page > 0 || data?.hasMore) && <div className="physical-actions">
      <button type="button" disabled={page === 0} onClick={() => setPage(value => value - 1)}>Previous</button>
      <span>Page {page + 1}</span>
      <button type="button" disabled={!data?.hasMore} onClick={() => setPage(value => value + 1)}>Next</button>
    </div>}
  </div>;
}
