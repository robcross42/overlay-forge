import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { type ReactNode, useCallback, useEffect, useMemo, useRef, useState } from "react";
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

const statusIntervalMs = 2_000;
const watchUpdated = "hockey-watch-updated";
const comcConnected = "hockey-watch-comc-connected";
const comcInterrupted = "hockey-watch-comc-interrupted";
const comcPasswordFill = "hockey-comc-password-fill-status";
const comcVerification = "hockey-watch-comc-verification";
const comcSignInAccess = "hockey-watch-comc-sign-in-access";

export interface ComcWorkspacePanels {
  connected: boolean;
  settings: ReactNode;
  verification: ReactNode;
}

export function NativeComcWatch({ sessionId, renderWorkspace, onStatus, refreshRevision }: {
  sessionId: string;
  renderWorkspace?: (panels: ComcWorkspacePanels) => ReactNode;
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
    Boolean(status?.connected || status?.phase === "complete" || signedIn);
  useEffect(() => {
    if (status) onStatus?.({ ...status, connected });
  }, [connected, onStatus, status]);

  const pollStatus = Boolean(renderWorkspace) && status?.available !== false;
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

  async function run(action: "connect" | "saved-login" | "reset" | "remember" | "forget") {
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
      }
      await refresh();
    } catch (cause) {
      if (action === "connect" || action === "saved-login" || action === "reset") setConnectionOpened(false);
      setError(typeof cause === "string" ? cause
        : cause instanceof Error ? cause.message : "Could not update the COMC session.");
    } finally {
      setPending(false);
    }
  }

  if (!renderWorkspace) return status?.available ? <ComcWatchNotice transport={transport} /> : null;

  const running = status?.phase === "running";
  const settings = <section className="panel native-comc-watch" aria-label="COMC session settings">
    <h2>COMC session</h2>
    {status?.available ? <>
      <div className="actions">
        <button type="button" disabled={pending || running} onClick={() => void run("connect")}>
          Connect COMC
        </button>
        <button type="button" disabled={pending || running || verificationStatus !== null} onClick={() => void run("reset")}>
          Reset COMC session
        </button>
      </div>
      <div className="actions">
        <button type="button" disabled={pending || running} onClick={() => void run("remember")}>Remember COMC password</button>
        <button type="button" disabled={pending || running} onClick={() => void run("saved-login")}>Use saved COMC password</button>
        <button type="button" disabled={pending} onClick={() => void run("forget")}>Forget COMC password</button>
      </div>
      {passwordNotice && <p role="status">{passwordNotice}</p>}
      {signInAccess ? <p role="status">{signInAccess}</p>
        : connectionOpened && <p>Sign in to COMC. Overlay Forge will check the connection before bringing you back.</p>}
      {error && <p className="error" role="alert">{error}</p>}
    </> : <p role="status">{status?.message || (status ? "COMC sign-in is unavailable." : "Loading COMC settings…")}</p>}
  </section>;
  const verification = verificationStatus !== null && <p className="error" role="alert">
    COMC returned HTTP {verificationStatus}. Complete Cloudflare verification in the COMC window to continue.
  </p>;

  return renderWorkspace({ connected, settings, verification });
}
