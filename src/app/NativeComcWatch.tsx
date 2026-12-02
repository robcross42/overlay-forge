import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  ComcWatchNotice,
  comcWatchUpdateEvent,
  type ComcWatchTransport,
} from "../../modules/hockey-cards/src/ComcWatchNotice";
import "./native-comc-watch.css";

interface WatchStatus {
  available: boolean;
  enabled: boolean;
  phase: "idle" | "running" | "needs_sign_in" | "paused" | "complete";
  scannedPages: number;
  lastScanAt: string | null;
  message: string | null;
}

const watchPageCount = 10;
const statusIntervalMs = 2_000;
const watchUpdated = "hockey-watch-updated";

export function NativeComcWatch({ sessionId, showControls }: {
  sessionId: string;
  showControls: boolean;
}) {
  const [status, setStatus] = useState<WatchStatus>();
  const [connectionOpened, setConnectionOpened] = useState(false);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState("");
  const statusRequest = useRef(0);
  const transport = useMemo<ComcWatchTransport>(() => ({
    digest: () => invoke("hockey_watch_digest", { sessionId }),
    acknowledge: (ids) => invoke("hockey_watch_ack", { sessionId, ids }),
  }), [sessionId]);

  const refresh = useCallback(async () => {
    const request = ++statusRequest.current;
    const next = await invoke<WatchStatus>("hockey_watch_status", { sessionId });
    if (request === statusRequest.current) setStatus(next);
  }, [sessionId]);

  const pollStatus = showControls && status?.available !== false;
  useEffect(() => {
    const update = () => { void refresh().catch(() => undefined); };
    const refreshWhileVisible = () => {
      if (document.visibilityState === "visible") update();
    };
    const subscription = listen(watchUpdated, () => {
      update();
      window.dispatchEvent(new Event(comcWatchUpdateEvent));
    });
    update();
    window.addEventListener("focus", update);
    const timer = pollStatus ? window.setInterval(refreshWhileVisible, statusIntervalMs) : undefined;
    return () => {
      ++statusRequest.current;
      window.removeEventListener("focus", update);
      window.clearInterval(timer);
      void subscription.then(unlisten => unlisten()).catch(() => undefined);
    };
  }, [pollStatus, refresh]);

  async function run(action: "connect" | "scan" | "toggle") {
    if (!status || pending) return;
    setPending(true);
    setError("");
    try {
      switch (action) {
        case "connect":
          await invoke("hockey_watch_connect", { sessionId });
          setConnectionOpened(true);
          break;
        case "scan":
          await invoke("hockey_watch_scan", { sessionId });
          setConnectionOpened(false);
          break;
        case "toggle":
          await invoke("hockey_watch_set_enabled", { sessionId, enabled: !status.enabled });
          setConnectionOpened(false);
          break;
      }
      await refresh();
    } catch (cause) {
      setError(typeof cause === "string" ? cause
        : cause instanceof Error ? cause.message : "Could not update the COMC watch.");
    } finally {
      setPending(false);
    }
  }

  if (!status?.available) {
    return showControls && status?.message ? <p className="error" role="alert">{status.message}</p> : null;
  }
  const running = status.phase === "running";
  const reconnect = status.phase === "needs_sign_in";
  const phaseLabel = running ? `Scanning page ${Math.min(status.scannedPages + 1, watchPageCount)} of ${watchPageCount}…`
    : reconnect ? "Sign in to COMC to continue."
    : status.phase === "paused" ? "Watch paused."
    : status.enabled ? "Hourly watch on." : "Hourly watch off.";

  return <>
    <ComcWatchNotice transport={transport} />
    {showControls && <section className="panel native-comc-watch" aria-label="COMC watch controls">
      <h2>COMC watch</h2>
      <div className="actions">
        <button type="button" disabled={pending || running} onClick={() => void run("connect")}>
          {reconnect ? "Reconnect COMC" : "Connect COMC"}
        </button>
        <button type="button" disabled={pending || running} onClick={() => void run("scan")}>Scan now</button>
        <button type="button" disabled={pending || (running && !status.enabled)} onClick={() => void run("toggle")}>
          {status.enabled ? "Pause hourly watch" : "Enable hourly watch"}
        </button>
      </div>
      {connectionOpened && <p>Sign in in the COMC window, then choose Scan now or Enable hourly watch.</p>}
      <p role="status">{status.message ?? phaseLabel}</p>
      {running && <progress aria-label="COMC watch pages completed" value={status.scannedPages} max={watchPageCount} />}
      {status.lastScanAt && <p className="muted">Last completed scan{" "}
        <time dateTime={status.lastScanAt}>{new Date(status.lastScanAt).toLocaleString()}</time>
      </p>}
      {error && <p className="error" role="alert">{error}</p>}
    </section>}
  </>;
}
