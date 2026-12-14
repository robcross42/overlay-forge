import { useEffect, useRef, useState } from "react";
import { Catalog, CredentialRef, ItemKind, VaultClient, VaultItem, VaultStatus } from "./client";
import "./vault.css";
import { errorMessage } from "../shared/errors";

const authenticationCommand = '& "$env:LOCALAPPDATA\\OverlayForge\\tools\\dashlane\\dcli.exe" sync';

export function DashlaneWorkspace({ client }: { client: VaultClient }) {
  const [status, setStatus] = useState<VaultStatus>();
  const [kind, setKind] = useState<ItemKind>("login");
  const [search, setSearch] = useState("");
  const [catalog, setCatalog] = useState<Catalog>();
  const [selected, setSelected] = useState<VaultItem>();
  const [revealed, setRevealed] = useState<{ field: string; value: string }>();
  const [binding, setBinding] = useState<CredentialRef | null>();
  const [field, setField] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const epoch = useRef(0);
  const revealEpoch = useRef(0);
  const mounted = useRef(true);
  const pending = useRef(false);

  function hide() { revealEpoch.current++; setRevealed(undefined); }
  async function run(task: (current: () => boolean) => Promise<void>) {
    if (pending.current) return;
    pending.current = true;
    const version = ++epoch.current;
    const current = () => mounted.current && epoch.current === version;
    setRevealed(undefined); setError(""); setNotice(""); setBusy(true);
    try { await task(current); }
    catch (cause) {
      if (current()) setError(errorMessage(cause, "The Dashlane request could not complete."));
    } finally {
      pending.current = false;
      if (mounted.current) setBusy(false);
    }
  }
  async function refresh() {
    await run(async current => {
      setCatalog(undefined); setSelected(undefined); setStatus(undefined);
      const binding = await client.binding();
      if (current()) setBinding(binding);
      const status = await client.status();
      if (current()) setStatus(status);
    });
  }
  useEffect(() => {
    mounted.current = true;
    // Defer one tick so React StrictMode's setup/cleanup probe cannot strand the initial request.
    const initial = window.setTimeout(() => void refresh(), 0);
    const clear = () => hide();
    const visibility = () => { if (document.hidden) clear(); };
    window.addEventListener("blur", clear);
    document.addEventListener("visibilitychange", visibility);
    return () => {
      mounted.current = false; epoch.current++;
      window.clearTimeout(initial);
      window.removeEventListener("blur", clear);
      document.removeEventListener("visibilitychange", visibility);
    };
  }, [client]);
  useEffect(() => {
    if (!revealed) return;
    const timer = window.setTimeout(hide, 60_000);
    return () => window.clearTimeout(timer);
  }, [revealed]);

  function select(item: VaultItem) {
    hide(); setSelected(item); setField(item.fields.includes("password") ? "password" : item.fields[0] ?? "");
    setNotice(""); setError("");
  }
  const ready = status?.state === "ready";
  return <section className="panel vault-workspace">
    <header className="row"><h1>Dashlane</h1><button disabled={busy} onClick={() => void refresh()}>Refresh status</button></header>
    <p>Read-only access to your Dashlane vault. Reveal one field at a time; values hide after one minute, when this window loses focus, or when you leave this workspace.</p>
    <p role="status">{busy ? "Working with Dashlane…" : status?.message ?? "Check status to connect to Dashlane."}</p>
    {error && <p role="alert" className="error">{error}</p>}
    {notice && <p role="status">{notice}</p>}
    <details open={!ready}>
      <summary>Install, register or unlock the CLI</summary>
      <p>Use Dashlane’s signed Windows x64 executable. Save it as <code>%LOCALAPPDATA%\OverlayForge\tools\dashlane\dcli.exe</code>. Version 6.2642.0 starts on this PC; 6.2649.1 currently fails at startup because a bundled file is missing.</p>
      <button disabled={busy} onClick={() => void run(async () => { await client.installationGuide(); })}>Open Dashlane installation guide</button>
      <p>In PowerShell, register or unlock your account using:</p><pre>{authenticationCommand}</pre>
      <p>Complete Dashlane’s prompts there, then refresh here. Passwordless accounts are unsupported. Background reads require the CLI’s OS-protected saved-master-password setting; Overlay Forge never asks for your master password.</p>
    </details>
    <div className="actions">
      <button disabled={busy || !ready} onClick={() => void run(async current => {
        setCatalog(undefined); setSelected(undefined);
        await client.sync(); const next = await client.status();
        if (current()) { setStatus(next); setNotice("Vault synchronized. Load items to see changes."); }
      })}>Synchronize</button>
      <button disabled={busy || !ready} onClick={() => void run(async current => {
        setCatalog(undefined); setSelected(undefined); setStatus(undefined);
        await client.lock();
        if (current()) setStatus({ state: "locked", message: "Dashlane CLI is locked. Unlock in PowerShell before reading again." });
      })}>Lock Dashlane CLI</button>
    </div>
    <form className="vault-search" onSubmit={event => {
      event.preventDefault();
      void run(async current => {
        setSelected(undefined); setCatalog(undefined);
        const result = await client.catalog(kind, search);
        if (current()) setCatalog(result);
      });
    }}>
      <label>Item type <select disabled={busy} value={kind} onChange={event => {
        hide(); setKind(event.target.value as ItemKind); setCatalog(undefined); setSelected(undefined);
      }}><option value="login">Logins</option><option value="note">Secure notes</option><option value="secret">Secrets</option></select></label>
      <label>Search <input maxLength={300} disabled={busy} value={search} placeholder="Title, website, username or email" onChange={event => { hide(); setSearch(event.target.value); }} /></label>
      <button disabled={busy || !ready}>Load items</button>
    </form>
    {catalog && <p>{catalog.matches} matching items. {catalog.matches > catalog.items.length && "Showing the first 200; narrow your search."}</p>}
    <div className="vault-columns">
      <div className="vault-items" role="list" aria-label="Vault items">
        {catalog?.items.map(item => <div role="listitem" key={item.item.id}><button disabled={busy} aria-pressed={selected?.item.id === item.item.id}
          onClick={() => select(item)}>{item.title || "Untitled item"}</button></div>)}
        {catalog?.matches === 0 && <p>No matching items.</p>}
      </div>
      {selected && <section className="vault-detail" aria-label="Selected vault item">
        <h2>{selected.title || "Untitled item"}</h2>
        <small>Item ID: {selected.item.id}</small>
        {selected.fields.map(name => <div className="vault-field" key={name}>
          <strong>{name}</strong>
          <button disabled={busy} onClick={() => {
            if (revealed?.field === name) { hide(); return; }
            void run(async current => {
              const revealVersion = revealEpoch.current;
              const result = await client.reveal({ item: selected.item, field: name });
              if (current() && revealEpoch.current === revealVersion) setRevealed({ field: name, value: result.value });
            });
          }}>{revealed?.field === name ? "Hide" : "Reveal"}</button>
          {revealed?.field === name && <>
            <pre className="vault-value">{revealed.value}</pre>
            <button onClick={() => {
              void navigator.clipboard.writeText(revealed.value).then(() => setNotice("Copied. Your system clipboard or clipboard history may retain this value."),
                () => setError("Clipboard access failed. You can select the revealed text to copy it manually."));
            }}>Copy {name}</button>
          </>}
        </div>)}
      </section>}
    </div>
    <section className="vault-section">
      <h2>Shared credential access</h2>
      <p>GitHub is the first connected consumer. Its API token goes directly from Dashlane to the native GitHub client. Other modules and AI receive no vault access.</p>
      <p>{binding ? `GitHub uses Dashlane item ${binding.item.id}, field ${binding.field}.` : "GitHub uses its directly configured credential."}</p>
      {selected && <div className="actions"><label>Token field <select disabled={busy} value={field} onChange={event => setField(event.target.value)}>
        {selected.fields.map(name => <option key={name}>{name}</option>)}
      </select></label><button disabled={busy || !ready || !field} onClick={() => void run(async current => {
        const reference = { item: selected.item, field };
        await client.bind(reference);
        if (current()) { setBinding(reference); setNotice("GitHub binding saved. Open GitHub to use it."); }
      })}>Use selected field for GitHub</button></div>}
      <button disabled={busy || !binding} onClick={() => void run(async current => {
        await client.bind(null);
        if (current()) { setBinding(null); setNotice("GitHub now uses its directly configured credential. The vault item was not changed."); }
      })}>Use direct GitHub credential</button>
      <p>Direct credentials use the existing <code>OVERLAY_FORGE_GITHUB_TOKEN</code> setup. A failing Dashlane binding reports an error; it does not silently change credential sources.</p>
    </section>
    <section className="vault-section">
      <h2>Encrypted backup</h2>
      <p>Saves Dashlane’s encrypted CLI SQLite backup after synchronization. Includes sensitive metadata and device material. Choose a private destination and keep your master password recoverable.</p>
      <p>This is not a .dash export. Recovery has not been validated; attachments and passkey recovery are not promised. Existing files are never overwritten.</p>
      <button disabled={busy || !ready} onClick={() => void run(async current => {
        const saved = await client.backup();
        if (current()) setNotice(saved ? "Encrypted CLI backup saved. Recovery remains unverified." : "Backup cancelled.");
      })}>Save encrypted CLI backup…</button>
    </section>
    <p className="muted">Payment cards, bank accounts, entry editing, attachments and passkeys are unavailable in this workspace. Use Dashlane’s own app for those operations.</p>
  </section>;
}
