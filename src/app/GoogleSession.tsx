import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { ReactNode, useEffect, useState } from "react";

export interface GoogleProfile { id: string; email: string | null; name: string | null; admin: boolean }
export interface GoogleSession {
  revision: number; sessionId: string; configured: boolean; clientConfigured: boolean; busy: boolean;
  profile: GoogleProfile | null; detail: string;
}

export function GoogleSessionGate({ children }: { children: (session: GoogleSession) => ReactNode }) {
  const [session, setSession] = useState<GoogleSession>();
  const [error, setError] = useState("");
  const [remember, setRemember] = useState(false);
  useEffect(() => {
    if (new URLSearchParams(window.location.search).get("surface") !== "quick") return;
    const escape = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        void invoke("hide_quick_prompt").catch(cause => setError(String(cause)));
      }
    };
    window.addEventListener("keydown", escape);
    return () => window.removeEventListener("keydown", escape);
  }, []);
  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;
    const refresh = async () => {
      try {
        const next = await invoke<GoogleSession>("identity_snapshot");
        if (active) setSession(old => !old || next.revision >= old.revision ? next : old);
      } catch (cause) { if (active) setError(String(cause)); }
    };
    void listen("identity-changed", () => void refresh()).then(stop => {
      if (!active) { stop(); return; }
      unlisten = stop;
      void refresh();
    }).catch(cause => { if (active) setError(String(cause)); });
    return () => { active = false; unlisten?.(); };
  }, []);
  const act = async (command: string) => {
    try {
      await invoke(command, { sessionId: session?.sessionId, ...(command === "identity_sign_in" ? { remember } : {}) });
      setError("");
    }
    catch (cause) { setError(String(cause)); }
  };
  if (!session || session.busy || !session.profile) return <main className="identity-shell">
    <section className="panel">
      <p role="status">{session?.detail ?? "Opening your local session…"}</p>
      {error && <p className="error" role="alert">{error}</p>}
      <p>Use your Google account to open the app. ChatGPT is available only to the administrator.</p>
      <p>Sign-in uses your system browser and requests your name and email. Gmail, Calendar and Drive access are separate permissions.</p>
      {session && (session.busy
        ? <button onClick={() => void act("identity_cancel")}>Cancel sign-in</button>
        : <><label><input type="checkbox" checked={remember} onChange={event => setRemember(event.target.checked)} /> Keep me signed in on this device</label>
          <button disabled={!session.configured || !session.clientConfigured} onClick={() => void act("identity_sign_in")}>Continue with Google</button>
          <button onClick={() => void act("identity_import_google_client")}>Import Google client JSON</button><p>Choose the JSON downloaded for the Overlay Forge Desktop OAuth client. Its client secret is imported natively into protected storage. You can reimport here to repair setup.</p></>)}
      {session && !session.configured && <div role="note">
        <p>Continue with Google also requires a local administrator Gmail address. Create <code>google-auth.json</code> with an <code>admin_email</code> field, then quit and reopen Overlay Forge.</p>
        <p>On Ubuntu, use <code>~/.local/share/com.overlayforge.desktop</code>, or <code>$XDG_DATA_HOME/com.overlayforge.desktop</code> if you set XDG_DATA_HOME. On Windows, use <code>%APPDATA%\com.overlayforge.desktop</code>.</p>
      </div>}
      <button onClick={() => void act("shutdown_app")}>Quit Overlay Forge</button>
    </section>
  </main>;
  return <>{children(session)}</>;
}

export function ProfileControls({ session, userView = false }: { session: GoogleSession; userView?: boolean }) {
  const [error, setError] = useState("");
  const [remember, setRemember] = useState(false);
  async function act(command: string) {
    try {
      await invoke(command, { sessionId: session.sessionId, ...(command === "identity_sign_in" ? { remember } : {}) });
      setError("");
    }
    catch (cause) { setError(String(cause)); }
  }
  return <section aria-label="Google account">
    <p role="status">{session.detail}</p>
    <p>{session.profile?.name ?? session.profile?.email ?? "Google account"} · {userView ? "User view" : session.profile?.admin ? "Administrator" : "Family member"}</p>
    {session.profile?.name && session.profile.email && <p>{session.profile.email}</p>}
    <label><input type="checkbox" checked={remember} onChange={event => setRemember(event.target.checked)} /> Keep me signed in after the next Google sign-in</label>
    <div className="actions"><button onClick={() => void act("identity_sign_in")}>Switch Google account</button>
      {session.profile?.admin && !userView && <button onClick={() => void act("identity_import_google_client")}>Import Google client JSON</button>}
      <button onClick={() => void act("identity_sign_out")}>Sign out of Overlay Forge</button></div>
    {error && <p className="error" role="alert">{error}</p>}
  </section>;
}
