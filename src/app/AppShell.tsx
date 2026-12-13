import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { ReactNode, useEffect, useMemo, useRef, useState } from "react";
import type { GoogleSession } from "./GoogleSession";
import { useNavigationPreference } from "./useNavigationPreference";
import { EmbeddedMedia } from "./EmbeddedMedia";
import { EmbeddedHockeyInventory } from "./EmbeddedHockeyInventory";
import { NativeComcWatch, type WatchStatus } from "./NativeComcWatch";
import { OwnerViewToggle } from "./OwnerViewToggle";
import { NavigationToggle } from "./NavigationToggle";
import { ProjectsModule } from "../projects/ProjectsModule";
import { ProjectsClient } from "../projects/client";

const adminPages = [
  "Home", "Media", "Local LLM Chat", "Projects", "Hockey Cards", "ChatGPT Chat",
  "GitHub", "Dashlane", "Monitoring", "Account", "Activity & Approvals", "Settings",
] as const;
const userPages = ["Media", "Settings"] as const;
export type AppPage = typeof adminPages[number];
interface Product { key: string; name: string; available: boolean }

export function AppShell({
  session, page, onPage, quick, children, userView = false, onSwitchView,
  onComcStatus, statusRevision,
}: {
  session: GoogleSession; page: AppPage; onPage: (page: AppPage) => void;
  quick: boolean;
  children: ReactNode;
  userView?: boolean;
  onSwitchView?: () => void;
  onComcStatus?: (status: WatchStatus) => void;
  statusRevision?: number;
}) {
  const navigation = useNavigationPreference(session.sessionId, !quick);
  const [productRevision, setProductRevision] = useState(0);
  const [products, setProducts] = useState<Product[]>([]);
  const [error, setError] = useState("");
  const [confirmQuit, setConfirmQuit] = useState(false);
  useEffect(() => {
    if (quick) return;
    let active = true;
    void invoke<Product[]>("list_products").then(items => { if (active) setProducts(items); })
      .catch(() => { if (active) setError("Could not load modules."); });
    const subscription = listen<string>("product-selected", event => {
      if (active && event.payload === "media") onPage("Media");
    });
    return () => { active = false; void subscription.then(stop => stop()).catch(() => undefined); };
  }, [quick, onPage, productRevision]);
  async function selectProduct(product: Product) {
    try { await invoke("launch_product", { productKey: product.key, sessionId: session.sessionId }); setError(""); }
    catch { setError(`Could not open ${product.name}.`); }
  }
  const administrator = !!session.profile?.admin && !userView;
  const projects = useMemo(() => new ProjectsClient(session.sessionId), [session.sessionId]);
  function openQuickPrompt() {
    void invoke("show_quick_prompt").catch(() => setError("Could not open the quick prompt."));
  }
  let content = children;
  if (!quick && page === "Media") {
    content = <EmbeddedMedia sessionId={session.sessionId} administrator={administrator} />;
  }
  if (!quick && page === "Projects") {
    content = administrator && <ProjectsModule client={projects} />;
  }
  if (!quick && page === "Hockey Cards") {
    content = administrator && <EmbeddedHockeyInventory sessionId={session.sessionId} />;
  }
  return <main className={quick ? "quick-shell" : `hub-shell${navigation.collapsed ? " navigation-collapsed" : ""}`}>
    {!quick && <aside id="main-navigation" hidden={navigation.collapsed}>
      <nav aria-label="Main navigation">
        {(administrator ? adminPages : userPages).filter(item => item !== "Dashlane" || navigator.userAgent.includes("Windows")).map(item => <button key={item}
          aria-current={page === item ? "page" : undefined} onClick={() => onPage(item)}>{item}</button>)}
        <div className="module-navigation">{products.filter(product => product.key !== "media").map(product => <button key={product.key}
          disabled={!product.available} onClick={() => void selectProduct(product)}>{product.name}</button>)}</div>
      </nav>
      {session.profile?.admin && onSwitchView && <OwnerViewToggle userView={userView} onToggle={onSwitchView} />}
      <button aria-label="Refresh modules" title="Refresh modules" onClick={() => setProductRevision(value => value + 1)}>↻</button>
      {administrator && page === "Home" && <button onClick={openQuickPrompt}>Open quick prompt</button>}
      <button onClick={() => setConfirmQuit(true)}>Quit</button>
    </aside>}
    {!quick && <NavigationToggle collapsed={navigation.collapsed} disabled={navigation.disabled}
      controls="main-navigation" onToggle={() => void navigation.toggle()} />}
    <div className="workspace-scroll">
      <section className={`workspace${quick ? "" : page === "Media" ? " workspace-media" : page === "Hockey Cards" ? " workspace-hockey" : ""}`} aria-label={quick ? "Quick prompt" : page}>
        {(quick || (administrator && page !== "Home")) && <div className="workspace-tools">
          {quick ? <>
            <button onClick={() => void invoke("show_main").catch(() => setError("Could not open the main app."))}>Open main app</button>
            <button onClick={() => void invoke("hide_quick_prompt").catch(() => setError("Could not hide the prompt."))}>Hide</button>
          </> : <button onClick={openQuickPrompt}>Open quick prompt</button>}
        </div>}
        {(error || navigation.error) && <p className="error" role="alert">{error || navigation.error}</p>}
        {!quick && administrator && <NativeComcWatch
          sessionId={session.sessionId} showControls={page === "Hockey Cards"}
          onStatus={onComcStatus} refreshRevision={statusRevision} />}
        {content}
      </section>
    </div>
    {confirmQuit && <QuitDialog onClose={() => setConfirmQuit(false)} />}
  </main>;
}

function QuitDialog({ onClose }: { onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [quitting, setQuitting] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    const element = dialog.current;
    if (element && !element.open) element.showModal();
  }, []);

  async function quit() {
    setQuitting(true);
    setError("");
    try {
      await invoke("shutdown_app");
    } catch (cause) {
      setError(typeof cause === "string" ? cause : "Could not quit the app.");
      setQuitting(false);
    }
  }

  return <dialog className="quit-dialog" ref={dialog} role="alertdialog"
    aria-labelledby="quit-title" aria-describedby="quit-description"
    onClose={onClose} onCancel={event => { if (quitting) event.preventDefault(); }}>
    <h2 id="quit-title">Quit Overlay Forge?</h2>
    <p id="quit-description">Unsent drafts will be cleared.</p>
    {error && <p className="error" role="alert">{error}</p>}
    <div className="actions">
      <button disabled={quitting} onClick={() => dialog.current?.close()}>Keep running</button>
      <button disabled={quitting} onClick={() => void quit()}>{quitting ? "Quitting…" : "Quit"}</button>
    </div>
  </dialog>;
}
