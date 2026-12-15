import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  ComcWatchNotice,
  comcWatchUpdateEvent,
  type ComcWatchTransport,
} from "../../modules/hockey-cards/src/ComcWatchNotice";
import "./native-comc-watch.css";

export interface WatchStatus {
  available: boolean;
  enabled: boolean;
  connected?: boolean;
  phase: "idle" | "running" | "needs_sign_in" | "paused" | "complete";
  scannedPages: number;
  lastScanAt: string | null;
  message: string | null;
}

const watchPageCount = 10;
const statusIntervalMs = 2_000;
const watchUpdated = "hockey-watch-updated";
const comcConnected = "hockey-watch-comc-connected";
const comcInterrupted = "hockey-watch-comc-interrupted";
const comcPasswordFill = "hockey-comc-password-fill-status";
const comcVerification = "hockey-watch-comc-verification";
const comcSignInAccess = "hockey-watch-comc-sign-in-access";

export function NativeComcWatch({ sessionId, showControls, onStatus, refreshRevision }: {
  sessionId: string;
  showControls: boolean;
  onStatus?: (status: WatchStatus) => void;
  refreshRevision?: number;
}) {
  const [status, setStatus] = useState<WatchStatus>();
  const [connectionOpened, setConnectionOpened] = useState(false);
  const [signedIn, setSignedIn] = useState(false);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState("");
  const [passwordNotice, setPasswordNotice] = useState("");
  const [verificationStatus, setVerificationStatus] = useState<number | null>(null);
  const [signInAccess, setSignInAccess] = useState("");
  const statusRequest = useRef(0);
  const transport = useMemo<ComcWatchTransport>(() => ({
    digest: () => invoke("hockey_watch_digest", { sessionId }),
    acknowledge: (ids) => invoke("hockey_watch_ack", { sessionId, ids }),
  }), [sessionId]);

  const refresh = useCallback(async () => {
    const request = ++statusRequest.current;
    const next = await invoke<WatchStatus>("hockey_watch_status", { sessionId });
    if (request === statusRequest.current) {
      setStatus(next);
      if (next.phase === "needs_sign_in") setSignedIn(false);
    }
  }, [sessionId]);

  const connected = status?.phase !== "needs_sign_in" &&
    (status?.connected || status?.phase === "complete" || signedIn);
  useEffect(() => {
    if (status) onStatus?.({ ...status, connected });
  }, [connected, onStatus, status]);

  const pollStatus = showControls && status?.available !== false;
  useEffect(() => {
    const update = () => { void refresh().catch(() => undefined); };
    const refreshWhileVisible = () => {
      if (document.visibilityState === "visible") update();
    };
    const subscriptions = [
      listen(watchUpdated, () => {
        update();
        window.dispatchEvent(new Event(comcWatchUpdateEvent));
      }),
      listen(comcConnected, () => {
        setConnectionOpened(false);
        setSignedIn(true);
        update();
      }),
      listen(comcInterrupted, () => {
        setConnectionOpened(false);
        setSignedIn(false);
        setError("The embedded COMC sign-in window stopped. Open it again to check your connection.");
      }),
      listen<string>(comcPasswordFill, ({ payload }) => setPasswordNotice(payload)),
      listen<number | null>(comcVerification, ({ payload }) => setVerificationStatus(payload)),
      listen<string>(comcSignInAccess, ({ payload }) => setSignInAccess(payload)),
    ];
    update();
    window.addEventListener("focus", update);
    const timer = pollStatus ? window.setInterval(refreshWhileVisible, statusIntervalMs) : undefined;
    return () => {
      ++statusRequest.current;
      window.removeEventListener("focus", update);
      window.clearInterval(timer);
      for (const subscription of subscriptions) {
        void subscription.then(unlisten => unlisten()).catch(() => undefined);
      }
    };
  }, [pollStatus, refresh, refreshRevision]);

  async function run(action: "connect" | "saved-login" | "reset" | "remember" | "forget" | "scan" | "toggle") {
    if (!status || pending) return;
    setPending(true);
    setError("");
    setPasswordNotice("");
    try {
      switch (action) {
        case "connect":
        case "saved-login":
        case "reset":
          setConnectionOpened(true);
          setSignInAccess("");
          await invoke("hockey_watch_connect", {
            sessionId,
            useSavedPassword: action === "saved-login",
            checkExisting: action === "connect" && Boolean(connected),
            resetSession: action === "reset",
          });
          if (action === "reset") setSignedIn(false);
          break;
        case "remember":
          if (await invoke<boolean>("hockey_comc_remember_password", { sessionId })) {
            setPasswordNotice("COMC password saved in GNOME Keyring.");
          }
          break;
        case "forget":
          await invoke("hockey_comc_forget_password", { sessionId });
          setPasswordNotice("Saved COMC password removed.");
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
      if (action === "connect" || action === "saved-login" || action === "reset") setConnectionOpened(false);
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
  const phaseLabel = running
    ? `Scanning page ${Math.min(status.scannedPages + 1, watchPageCount)} of ${watchPageCount}…`
    : reconnect ? "Sign in to COMC to continue."
    : status.phase === "paused" ? "Watch paused."
    : connected ? (status.enabled ? "Connected to COMC. Hourly watch on." : "Connected to COMC. Hourly watch off.")
    : status.enabled ? "Hourly watch on." : "Hourly watch off.";

  return <>
    <ComcWatchNotice transport={transport} />
    {showControls && <section className="panel native-comc-watch" aria-label="COMC watch controls">
      <h2>COMC watch</h2>
      <div className="actions">
        <button type="button" disabled={pending || running} onClick={() => void run("connect")}>
          {connected ? "Check COMC connection" : reconnect ? "Reconnect COMC" : "Connect COMC"}
        </button>
        <button type="button" disabled={pending || running || verificationStatus !== null} onClick={() => void run("reset")}>
          Reset COMC session
        </button>
        <button type="button" disabled={pending || running} onClick={() => void run("scan")}>Scan now</button>
        <button type="button" disabled={pending || (running && !status.enabled)} onClick={() => void run("toggle")}>
          {status.enabled ? "Pause hourly watch" : "Enable hourly watch"}
        </button>
      </div>
      <details>
        <summary>Saved COMC sign-in</summary>
        <div className="actions">
          <button type="button" disabled={pending || running} onClick={() => void run("remember")}>Remember COMC password</button>
          <button type="button" disabled={pending || running} onClick={() => void run("saved-login")}>Use saved COMC password</button>
          <button type="button" disabled={pending} onClick={() => void run("forget")}>Forget COMC password</button>
        </div>
      </details>
      {passwordNotice && <p role="status">{passwordNotice}</p>}
      {signInAccess ? <p role="status">{signInAccess}</p>
        : connectionOpened && <p>Sign in to COMC. Overlay Forge will check the connection before bringing you back.</p>}
      {verificationStatus !== null && <p role="status">
        COMC returned HTTP {verificationStatus}. Complete Cloudflare verification in the COMC window to continue the scan.
      </p>}
      <p role="status">{status.message ?? phaseLabel}</p>
      {running && <progress aria-label="COMC watch pages completed" value={status.scannedPages} max={watchPageCount} />}
      {status.lastScanAt && <p className="muted">Last completed scan{" "}
        <time dateTime={status.lastScanAt}>{new Date(status.lastScanAt).toLocaleString()}</time>
      </p>}
      {error && <p className="error" role="alert">{error}</p>}
    </section>}
  </>;
}
