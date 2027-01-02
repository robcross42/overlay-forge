import { Endeavours } from "../endeavours/Endeavours";
import { AdminHome, type AdminTiles } from "../app/AdminHome";
import { GitHubRepositories, githubTileStatus, type GitHubStatus, type GitHubTransport } from "../app/GitHubRepositories";
import { OwnerViewToggle } from "../app/OwnerViewToggle";
import { EmbeddedHockeyInventory } from "../app/EmbeddedHockeyInventory";
import { compactNavigationLabels } from "../app/navigationLabels";
import { useBrowserComcConnection } from "./useBrowserComcConnection";
import { useObservedComcCard } from "./comcSales";
import { useCallback, useEffect, useMemo, useState } from "react";
import { ProjectsModule } from "../projects/ProjectsModule";
import { EmbeddedMedia } from "../app/EmbeddedMedia";
import { BrowserClient, type BrowserSession, type ChatgptStatus } from "./client";
import { NavigationToggle } from "../app/NavigationToggle";
import { ComcWatchNotice } from "../../modules/hockey-cards/src/ComcWatchNotice";
import { LocalLlmChat } from "./LocalLlmChat";
import { BrowserMonitoring, browserChatgptTile } from "./BrowserAdminPages";
import { ChatgptBrowser } from "./ChatgptBrowser";

const pageLabels = { home: "Home", media: "Media", endeavours: "Endeavours", projects: "Projects", hockey: "Hockey Cards", chatgpt: "ChatGPT Chat", monitoring: "Monitoring", github: "GitHub", account: "Account", localChat: "Local LLM Chat" } as const;

export function BrowserApp() {
  const observedComcCard = useObservedComcCard();
  const [session, setSession] = useState<BrowserSession | null>();
  const [selectedPage, setPage] = useState<keyof typeof pageLabels>(() =>
    new URLSearchParams(window.location.search).has("chatgpt") ? "chatgpt" : "home");
  const adminView = !!session?.administrator;
  const localLlmVisible = adminView && !!session?.localLlmEnabled;
  const chatgptVisible = adminView && !!session?.chatgptEnabled;
  const page = selectedPage === "endeavours" && session?.endeavoursEnabled ? selectedPage
    : selectedPage === "endeavours" ? "media" : !adminView ? (selectedPage === "account" ? "account" : "media")
    : (selectedPage === "localChat" && !localLlmVisible) ||
    (selectedPage === "chatgpt" && !chatgptVisible) ||
    (selectedPage === "projects" && !session?.projectsEnabled) ||
    (selectedPage === "hockey" && !session?.hockeyInventoryEnabled) ? "media" : selectedPage;
  const [chatgpt, setChatgpt] = useState<ChatgptStatus>();
  const [chatgptError, setChatgptError] = useState(() =>
    new URLSearchParams(window.location.search).get("chatgpt") === "denied" ? "The ChatGPT sign-in callback could not be verified." : "");
  const [error, setError] = useState(() => new URLSearchParams(window.location.search).get("auth") === "denied"
    ? "Sign-in was unsuccessful or this email has not been approved. Contact the app owner." : "");
  const [busy, setBusy] = useState(false);
  const client = useMemo(() => new BrowserClient(() => setSession(null)), []);
  const transport = useMemo(() => session ? client.mediaTransport(session.csrfToken) : undefined, [client, session?.csrfToken]);
  const projects = useMemo(() => adminView && session?.projectsEnabled
    ? client.projectsTransport(session.csrfToken) : undefined,
    [adminView, client, session?.projectsEnabled, session?.csrfToken]);
  const hockey = useMemo(() => adminView && session?.hockeyInventoryEnabled
    ? client.hockeyDesktopTransport(session.csrfToken) : undefined,
    [adminView, client, session?.hockeyInventoryEnabled, session?.csrfToken]);
  const comc = useBrowserComcConnection(hockey, page === "hockey");
  const watch = useMemo(() => adminView && session?.hockeyWatchEnabled ? {
    digest: () => client.comcWatchDigest(session.csrfToken),
    acknowledge: (ids: number[]) => client.acknowledgeComcWatch(session.csrfToken, ids),
  } : undefined, [adminView, client, session?.hockeyWatchEnabled, session?.csrfToken]);
  const csrf = chatgptVisible ? session?.csrfToken : undefined;
  const [statusRevision, setStatusRevision] = useState(0);
  const refreshChatgpt = useCallback(() => {
    setChatgptError("");
    setStatusRevision((value) => value + 1);
  }, []);

  const githubCsrf = adminView ? session?.csrfToken : undefined;
  const [github, setGithub] = useState<GitHubStatus>();
  const githubTransport = useMemo<GitHubTransport | undefined>(() => githubCsrf ? {
    repositories: (page) => client.githubRepositories(githubCsrf, page),
    details: (name) => client.githubDetails(githubCsrf, name),
  } : undefined, [client, githubCsrf]);

  useEffect(() => {
    if (page !== "home" || !githubCsrf) return;
    let current = true;
    setGithub(undefined);
    void client.githubStatus(githubCsrf).then(
      result => { if (current) setGithub(result); },
      () => { if (current) setGithub({ state: "unavailable" }); },
    );
    return () => { current = false; };
  }, [client, githubCsrf, page, statusRevision]);

  useEffect(() => {
    let current = true;
    if (!csrf) {
      setChatgpt(undefined);
      return;
    }
    void client.chatgptStatus(csrf).then((value) => {
      if (current) setChatgpt(value);
    }).catch((cause: unknown) => {
      if (current) setChatgptError(cause instanceof Error ? cause.message : "ChatGPT status is unavailable.");
    });
    return () => { current = false; };
  }, [client, csrf, page, statusRevision]);
  useEffect(() => {
    let active = true;
    const refresh = () => {
      void client.session().then(value => { if (active) setSession(value); })
        .catch(() => { if (active) { setSession(null); setError("Browser server unavailable. Use the server URL, not the desktop development preview."); } });
    };
    refresh();
    window.addEventListener("focus", refresh);
    const parameters = new URLSearchParams(window.location.search);
    if (parameters.has("auth") || parameters.has("chatgpt")) window.history.replaceState(null, "", window.location.pathname);
    return () => { active = false; window.removeEventListener("focus", refresh); };
  }, [client]);
  async function switchView() {
    if (!session?.canPreviewFamily || busy) return;
    setBusy(true);
    setError("");
    try {
      const next = await client.setFamilyPreview(session.csrfToken, !session.familyPreview);
      setSession(next);
      setPage(next.familyPreview ? "media" : "home");
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not switch family preview.");
    } finally {
      setBusy(false);
    }
  }
  async function signIn() {
    setBusy(true);
    try { await client.signIn(); } catch (cause) { setError(cause instanceof Error ? cause.message : "Could not start sign-in."); setBusy(false); }
  }
  async function toggleNavigation() {
    if (!session || busy) return;
    const previous = session.navigationCollapsed;
    setBusy(true);
    setSession({ ...session, navigationCollapsed: !previous });
    try { await client.saveNavigation(session.csrfToken, !previous); setError(""); }
    catch { setSession(current => current ? { ...current, navigationCollapsed: previous } : null); setError("Could not save navigation preference."); }
    finally { setBusy(false); }
  }
  async function signOut() {
    if (!session) return;
    setBusy(true);
    try { await client.logout(session.csrfToken); setSession(null); setError(""); }
    catch { setError("Could not sign out. Please try again."); }
    finally { setBusy(false); }
  }
  if (!session) return <main className="identity-shell"><section className="panel" aria-label="Sign in">
    {session === undefined ? <p role="status">Opening your session…</p> : <>
      <p>Sign in with your approved Google account.</p>
      <button disabled={busy} onClick={() => void signIn()}>Continue with Google</button>
    </>}
    {error && <p className="error" role="alert">{error}</p>}
  </section></main>;
  const integrations: AdminTiles = {
    google: { status: "Signed in", tone: "connected", detail: session.email, open: () => setPage("account") },
    chatgpt: { ...browserChatgptTile(chatgptVisible, chatgpt, chatgptError), open: chatgptVisible ? () => setPage("chatgpt") : undefined },
    media: { status: "Available", tone: "connected", detail: "Shared media library", open: () => setPage("media") },
    projects: projects
      ? { status: "Available", tone: "connected", detail: "Private project catalog", open: () => setPage("projects") }
      : { status: "Unavailable", tone: "problem", detail: "Private project catalog" },
    github: { ...githubTileStatus(github), open: () => setPage("github") },
    hockey: hockey
      ? { status: "Available", tone: "connected", detail: "Saved COMC catalog data", open: () => setPage("hockey") }
      : { status: "Unavailable", tone: "problem", detail: "Saved COMC catalog data" },
    comc: {
      status: comc.panels.connected ? "Connected" : comc.panels.connecting ? "Connecting…" : "Not connected",
      tone: comc.panels.connected ? "connected" : "attention",
      detail: hockey ? comc.statusError || "COMC session on the Ubuntu desktop" : undefined,
      open: hockey ? () => setPage("hockey") : undefined,
    },
    "local-llm": { status: localLlmVisible ? "Configured" : "Not connected", tone: "attention",
      detail: localLlmVisible ? "Ubuntu model. Availability is checked when you send a message." : undefined,
      open: localLlmVisible ? () => setPage("localChat") : undefined },
  };
  const collapsed = !adminView && session.navigationCollapsed;
  const navigation: (keyof typeof pageLabels)[] = [
    ...(adminView ? ["home" as const] : []),
    "media",
    ...(session.endeavoursEnabled ? ["endeavours" as const] : []),
    ...(localLlmVisible ? ["localChat" as const] : []),
    ...(projects ? ["projects" as const] : []),
    ...(hockey ? ["hockey" as const] : []),
    ...(chatgptVisible ? ["chatgpt" as const] : []),
    ...(adminView ? ["github", "monitoring"] as const : []),
    "account",
  ];
  return <main className={`hub-shell${adminView ? " desktop-shell" : collapsed ? " navigation-collapsed" : ""}`}>
    <aside id="browser-navigation" className={adminView ? "desktop-rail" : undefined} hidden={collapsed}>
      <nav aria-label="Main navigation">
        {navigation.map(item => <button key={item} aria-current={page === item ? "page" : undefined}
          aria-label={adminView ? pageLabels[item] : undefined} title={adminView ? pageLabels[item] : undefined}
          onClick={() => setPage(item)}>{adminView ? compactNavigationLabels[pageLabels[item]] : pageLabels[item]}</button>)}
      </nav>
      {adminView ? <div className="desktop-rail-actions">
        {session.canPreviewFamily && <OwnerViewToggle compact familyPreview userView={false} disabled={busy} onToggle={() => void switchView()} />}
        <button disabled={busy} aria-label="Sign out" title="Sign out" onClick={() => void signOut()}>OUT</button>
      </div> : <>
        <button disabled={busy} onClick={() => void signOut()}>Sign out</button>
      </>}
    </aside>
    {!adminView && <NavigationToggle collapsed={collapsed} disabled={busy}
      controls="browser-navigation" onToggle={() => void toggleNavigation()} />}
    <div className="workspace-scroll"><section className={`workspace${page === "media" ? " workspace-media" : page === "hockey" ? " workspace-hockey" : ""}`} aria-label={pageLabels[page]}>
      {error && <p className="error" role="alert">{error}</p>}
      {session.canPreviewFamily && session.familyPreview && <div className="panel">
        <p role="status">Previewing family access</p>
        <OwnerViewToggle familyPreview userView disabled={busy} onToggle={() => void switchView()} />
      </div>}
      {session.endeavoursEnabled && (page === "endeavours" || adminView) &&
        <Endeavours key={session.csrfToken + String(adminView)} client={client} session={session}
          visible={page === "endeavours"} navigate={() => setPage("endeavours")} />}
      {watch && page !== "hockey" && <ComcWatchNotice key={`watch:${session.csrfToken}`} transport={watch} linkListings />}
      {page === "media" && transport && <EmbeddedMedia sessionId="browser" administrator={false} transport={transport} />}
      {localLlmVisible && <div hidden={page !== "localChat"}>
        <LocalLlmChat key={session.csrfToken} client={client} csrf={session.csrfToken} />
      </div>}
      {page === "projects" && projects && <ProjectsModule key={`projects:${session.csrfToken}`} client={projects} />}
      {page === "hockey" && hockey && <EmbeddedHockeyInventory key={session.csrfToken} sessionId="browser"
        transport={hockey} panels={comc.panels} observedCard={observedComcCard} />}
      {page === "home" && <AdminHome tiles={integrations} refresh={refreshChatgpt} />}
      {page === "github" && githubTransport && <GitHubRepositories transport={githubTransport} />}
      {page === "monitoring" && <BrowserMonitoring chatgpt={chatgpt} error={chatgptError} refresh={refreshChatgpt} />}
      {csrf && <div hidden={page !== "chatgpt"}>
        <ChatgptBrowser key={csrf} client={client} csrf={csrf} status={chatgpt} refresh={refreshChatgpt} statusError={chatgptError} />
      </div>}
      {page === "account" && <section className="panel">
        <p>{session.name ?? session.email}</p><p>{session.email}</p>
        <button disabled={busy} onClick={() => void signOut()}>Sign out</button>
      </section>}
    </section></div>
  </main>;
}
