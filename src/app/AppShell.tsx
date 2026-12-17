import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { ReactNode, useEffect, useMemo, useRef, useState } from "react";
import type { GoogleSession } from "./GoogleSession";
import { EmbeddedMedia } from "./EmbeddedMedia";
import { EmbeddedHockeyInventory } from "./EmbeddedHockeyInventory";
import { NativeComcWatch, type WatchStatus } from "./NativeComcWatch";
import { OwnerViewToggle } from "./OwnerViewToggle";
import { ProjectsModule } from "../projects/ProjectsModule";
import { ProjectsClient } from "../projects/client";

const adminPages = [
  "Home", "Media", "Local LLM Chat", "Projects", "Hockey Cards", "ChatGPT Chat",
  "GitHub", "Monitoring", "Account", "Activity & Approvals", "Settings",
] as const;
const userPages = ["Media", "Settings"] as const;
export type AppPage = typeof adminPages[number];
const pageLabels: Record<AppPage, string> = {
  Home: "⌂",
  Media: "▶",
  "Local LLM Chat": "LLM",
  Projects: "PRJ",
  "Hockey Cards": "HC",
  "ChatGPT Chat": "GPT",
  GitHub: "GH",
  Monitoring: "MON",
  Account: "ACC",
  "Activity & Approvals": "ACT",
  Settings: "⚙",
};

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
  const externalProducts = products.filter(product => product.key !== "media");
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
  return <main className={quick ? "quick-shell" : "hub-shell desktop-shell"}>
    {!quick && <aside className="desktop-rail">
      <nav aria-label="Main navigation">
        {(administrator ? adminPages : userPages).map(item => <button key={item}
          aria-label={item} title={item} aria-current={page === item ? "page" : undefined}
          onClick={() => onPage(item)}>{pageLabels[item]}</button>)}
        {externalProducts.length > 0 && <div className="module-navigation">
          {externalProducts.map(product => <button key={product.key}
            aria-label={product.name} title={product.name} disabled={!product.available}
            onClick={() => void selectProduct(product)}>{product.name.slice(0, 3).toUpperCase()}</button>)}
        </div>}
      </nav>
      <div className="desktop-rail-actions">
        {session.profile?.admin && onSwitchView && <OwnerViewToggle compact userView={userView} onToggle={onSwitchView} />}
        <button aria-label="Refresh modules" title="Refresh modules" onClick={() => setProductRevision(value => value + 1)}>↻</button>
        {administrator && page === "Home" && <button aria-label="Open quick prompt" title="Open quick prompt" onClick={openQuickPrompt}>QP</button>}
        <button aria-label="Quit" title="Quit" onClick={() => setConfirmQuit(true)}>⏻</button>
      </div>
    </aside>}
    <div className="workspace-scroll">
      <section className={`workspace${quick ? "" : page === "Media" ? " workspace-media" : page === "Hockey Cards" ? " workspace-hockey" : ""}`} aria-label={quick ? "Quick prompt" : page}>
        {(quick || (administrator && page !== "Home" && page !== "Hockey Cards")) && <div className="workspace-tools">
          {quick ? <>
            <button onClick={() => void invoke("show_main").catch(() => setError("Could not open the main app."))}>Open main app</button>
            <button onClick={() => void invoke("hide_quick_prompt").catch(() => setError("Could not hide the prompt."))}>Hide</button>
          </> : <button onClick={openQuickPrompt}>Open quick prompt</button>}
        </div>}
        {error && <p className="error" role="alert">{error}</p>}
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
