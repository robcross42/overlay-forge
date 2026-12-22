import { useCallback, useEffect, useRef, useState } from "react";
import type { HockeyTransport } from "../app/hockeyTransport";
import type { ComcWorkspacePanels, WatchStatus } from "../app/NativeComcWatch";
import { searchError } from "../app/comcSearch";
import "../app/native-comc-watch.css";

type ConnectionStatus = WatchStatus & { connecting?: boolean };

/** The browser can start sign-in on Ubuntu and poll the existing native connection. */
export function useBrowserComcConnection(transport: HockeyTransport | undefined, workspaceVisible: boolean) {
  const [status, setStatus] = useState<ConnectionStatus>();
  const [statusError, setStatusError] = useState("");
  const [connectError, setConnectError] = useState("");
  const [signInRequested, setSignInRequested] = useState(false);
  const [pending, setPending] = useState(false);
  const pendingRef = useRef(false);
  const automaticAttempted = useRef(false);
  const pollRequest = useRef(0);
  const ownerTransport = useRef(transport);
  const statusTransport = useRef<HockeyTransport | undefined>(undefined);
  ownerTransport.current = transport;

  useEffect(() => {
    statusTransport.current = undefined;
    setStatus(undefined);
    setStatusError("");
    setConnectError("");
    setSignInRequested(false);
    setPending(false);
    pendingRef.current = false;
    automaticAttempted.current = false;
    if (!transport) return;
    const remote: HockeyTransport = transport;
    let active = true;
    let timer: number | undefined;

    async function refresh() {
      if (document.visibilityState === "visible") {
        const request = ++pollRequest.current;
        try {
          const result = await remote.command<ConnectionStatus>("hockey_watch_status");
          if (active && request === pollRequest.current) {
            statusTransport.current = remote;
            setStatus(result);
            setStatusError("");
          }
        } catch (cause) {
          if (active && request === pollRequest.current) {
            statusTransport.current = undefined;
            setStatus(undefined);
            setStatusError(searchError(cause, "Could not reach COMC on the Ubuntu desktop."));
          }
        }
      }
      if (active) timer = window.setTimeout(refresh, 2_000);
    }

    void refresh();
    return () => {
      active = false;
      ++pollRequest.current;
      if (timer !== undefined) window.clearTimeout(timer);
    };
  }, [transport]);

  const connected = status?.phase !== "needs_sign_in" && Boolean(status?.connected);
  useEffect(() => {
    if (connected) {
      automaticAttempted.current = false;
      setSignInRequested(false);
      setConnectError("");
    }
    if (!workspaceVisible) automaticAttempted.current = false;
  }, [connected, workspaceVisible]);

  const connect = useCallback(async (explicit: boolean, resetSession = false) => {
    if (!transport || statusTransport.current !== transport || !status?.available || (connected && !resetSession) || pendingRef.current
      || status.phase === "running" || status.connecting || (!explicit && automaticAttempted.current)) return;
    automaticAttempted.current = true;
    pendingRef.current = true;
    setPending(true);
    setConnectError("");
    setSignInRequested(false);
    try {
      const result = await transport.command<ConnectionStatus>("hockey_watch_connect", { resetSession });
      if (ownerTransport.current === transport) {
        ++pollRequest.current;
        setStatus(result);
        setSignInRequested(true);
      }
    } catch (cause) {
      if (ownerTransport.current === transport) setConnectError(searchError(cause, "Could not start COMC sign-in on Ubuntu."));
    } finally {
      if (ownerTransport.current === transport) {
        pendingRef.current = false;
        setPending(false);
      }
    }
  }, [transport, status?.available, status?.phase, status?.connecting, connected]);

  const ensureConnected = useCallback(() => { void connect(false); }, [connect]);
  useEffect(() => {
    if (workspaceVisible && !connected) ensureConnected();
  }, [workspaceVisible, connected, ensureConnected]);

  const message = connectError || statusError || status?.message;
  const verification = !connected && status?.connecting && signInRequested && !message && <p role="status">
    Signing in with the saved credentials on Ubuntu.
  </p>;
  const panels: ComcWorkspacePanels = {
    connected,
    connecting: pending || Boolean(status?.connecting),
    ensureConnected,
    connectionNotice: !connected && message ? <p role="alert">{message}</p> : null,
    verification,
    settings: <section className="panel native-comc-watch" aria-label="COMC session settings">
      <h2>COMC session</h2>
      <div className="actions">
        <button type="button" disabled={pending || connected || !status?.available || status?.phase === "running" || status?.connecting}
          onClick={() => void connect(true)}>Connect COMC on Ubuntu</button>
        <button type="button" disabled={pending || !status?.available || status?.phase === "running" || status?.connecting}
          onClick={() => void connect(true, true)}>Reset COMC session on Ubuntu</button>
      </div>
      <p>COMC sign-in and saved credentials are managed on the Ubuntu desktop.</p>
      {connectError ? <p role="alert">{connectError}</p> : connected ? <p role="status">COMC is connected.</p> : message ? <p role="alert">{message}</p>
        : !status && <p role="status">Checking the Ubuntu desktop connection…</p>}
    </section>,
  };

  return { panels, status, statusError };
}
