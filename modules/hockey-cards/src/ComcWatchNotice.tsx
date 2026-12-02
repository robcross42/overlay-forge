import { useEffect, useRef, useState } from "react";
import { comcSalesUrl } from "./comcCapture";
import "./comc-watch.css";

export interface ComcWatchAlert {
  id: number;
  kind: "first_seen" | "price_drop";
  title: string;
  listingUrl: string;
  observedAt: string;
  askingCents: number | null;
  priorAskingCents: number | null;
  availableCopies: number | null;
}

export interface ComcWatchDigest {
  alerts: ComcWatchAlert[];
  lastScanAt: string | null;
}

export interface ComcWatchTransport {
  digest: () => Promise<ComcWatchDigest>;
  acknowledge: (ids: number[]) => Promise<void>;
}

export const comcWatchUpdateEvent = "overlay-forge:comc-watch";

const refreshIntervalMs = 30_000;
const acknowledgementBatchSize = 1_000;
const usd = new Intl.NumberFormat("en-US", {
  style: "currency",
  currency: "USD",
  currencyDisplay: "code",
});

function ComcWatchRow({ alert, linkListings }: { alert: ComcWatchAlert; linkListings: boolean }) {
  const listing = linkListings && comcSalesUrl(new URL(alert.listingUrl, window.location.origin));
  const when = new Date(alert.observedAt).toLocaleString();
  return <li>
    <strong>{alert.kind === "price_drop" ? "Scarce card price drop" : "First seen"}</strong>
    <div>{listing
      ? <a href={listing} target="_blank" rel="noreferrer">{alert.title}</a>
      : alert.title}</div>
    <p className="muted">
      {alert.priorAskingCents !== null && <>{usd.format(alert.priorAskingCents / 100)} → </>}
      {alert.askingCents === null ? "Asking price unavailable" : `${usd.format(alert.askingCents / 100)} asking`}
      {" · "}{alert.availableCopies === null
        ? "Unknown copy count"
        : `${alert.availableCopies} for sale`} · Observed <time dateTime={alert.observedAt}>{when}</time>
    </p>
  </li>;
}

export function ComcWatchNotice({ transport, linkListings = false }: {
  transport: ComcWatchTransport;
  linkListings?: boolean;
}) {
  const [digest, setDigest] = useState<ComcWatchDigest>();
  const [open, setOpen] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const dialog = useRef<HTMLDialogElement>(null);
  const newestShown = useRef(0);
  const acknowledging = useRef(false);
  const digestVersion = useRef(0);

  useEffect(() => {
    let active = true;
    let reading = false;
    async function refresh() {
      if (document.visibilityState !== "visible" || reading || acknowledging.current) return;
      const version = digestVersion.current;
      reading = true;
      try {
        const result = await transport.digest();
        if (!active || digestVersion.current !== version) return;
        setDigest(result);
        const newest = result.alerts.reduce((id, alert) => Math.max(id, alert.id), 0);
        if (newest > newestShown.current && document.visibilityState === "visible") {
          newestShown.current = newest;
          setOpen(true);
        }
      } catch {
        // Keep the last digest through a connection failure and retry in the foreground.
      } finally {
        reading = false;
      }
    }
    void refresh();
    const timer = window.setInterval(refresh, refreshIntervalMs);
    window.addEventListener("focus", refresh);
    window.addEventListener(comcWatchUpdateEvent, refresh);
    document.addEventListener("visibilitychange", refresh);
    return () => {
      active = false;
      window.clearInterval(timer);
      window.removeEventListener("focus", refresh);
      window.removeEventListener(comcWatchUpdateEvent, refresh);
      document.removeEventListener("visibilitychange", refresh);
    };
  }, [transport]);

  const hasAlerts = Boolean(digest?.alerts.length);
  useEffect(() => {
    const element = dialog.current;
    if (open && hasAlerts && element && !element.open) element.showModal();
    return () => element?.close();
  }, [open, hasAlerts]);

  async function acknowledge() {
    if (!digest?.alerts.length || acknowledging.current) return;
    const ids = digest.alerts.map(alert => alert.id);
    const acknowledged = new Set<number>();
    acknowledging.current = true;
    digestVersion.current += 1;
    setSaving(true);
    setError("");
    try {
      for (let offset = 0; offset < ids.length; offset += acknowledgementBatchSize) {
        const batch = ids.slice(offset, offset + acknowledgementBatchSize);
        await transport.acknowledge(batch);
        for (const id of batch) acknowledged.add(id);
      }
      setOpen(false);
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not mark the alerts reviewed.");
    } finally {
      setDigest(current => current && ({
        ...current,
        alerts: current.alerts.filter(alert => !acknowledged.has(alert.id)),
      }));
      acknowledging.current = false;
      setSaving(false);
    }
  }

  function reviewLater() {
    if (!saving) {
      setOpen(false);
      setError("");
    }
  }

  if (!digest?.alerts.length) return null;
  return <>
    <div className="comc-watch-notice">
      <button type="button" onClick={() => setOpen(true)}>
        COMC watch · {digest.alerts.length} unread
      </button>
    </div>
    <dialog className="comc-watch-digest" ref={dialog} aria-labelledby="comc-watch-title"
      onCancel={event => { event.preventDefault(); reviewLater(); }}>
      <header>
        <h2 id="comc-watch-title">COMC watch</h2>
        <p className="muted">Recently Added Hockey · Rookie Cards · Serial Numbered</p>
        <p>First-seen cards and price drops on cards with up to 99 copies for sale. Times show when Overlay Forge observed each change.</p>
        {digest.lastScanAt && <p className="muted">
          Last completed scan <time dateTime={digest.lastScanAt}>{new Date(digest.lastScanAt).toLocaleString()}</time>
        </p>}
      </header>
      <ol>
        {digest.alerts.map(alert => <ComcWatchRow key={alert.id} alert={alert} linkListings={linkListings} />)}
      </ol>
      {error && <p className="error" role="alert">{error}</p>}
      <footer className="actions">
        <button type="button" autoFocus disabled={saving} onClick={reviewLater}>Review later</button>
        <button type="button" disabled={saving} onClick={() => void acknowledge()}>
          {saving ? "Saving…" : "Mark these reviewed"}
        </button>
      </footer>
    </dialog>
  </>;
}
