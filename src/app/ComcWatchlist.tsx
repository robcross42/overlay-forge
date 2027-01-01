import { useEffect, useMemo, useState } from "react";
import { comcDollars, searchError } from "./comcSearch";
import { tiers, type Player, type WatchConfig, WatchlistClient } from "./watchlistClient";
import type { HockeyTransport } from "./hockeyTransport";
import { ComcWatchResults } from "./ComcWatchResults";

function Amount({ label, value, change, min = 0, max = 10000000, whole, optional }: {
  label: string; value: number | null; change: (value: number | null) => void;
  min?: number; max?: number; whole?: boolean; optional?: boolean;
}) {
  const scale = whole ? 1 : 100;
  return <label>{label}
    <input type="number" min={min} max={max} required={!optional} step={1 / scale}
      defaultValue={value == null ? "" : (value / scale).toFixed(whole ? 0 : 2)}
      onChange={event => change(event.target.value === "" ? null : Math.round(event.target.valueAsNumber * scale))} />
  </label>;
}

function WatchSettings({ config, update }: { config: WatchConfig; update: (changes: Partial<WatchConfig>) => void }) {
  return <>
    <fieldset className="hockey-search-editor">
      <legend>Price tiers · USD</legend>
      <div className="comc-inventory-filters">
        {(["superstar", "lower"] as const).map(tier => <div className="watch-band" key={tier}>
          <Amount label={tiers[tier] + " min"} value={config[tier].minCents}
            change={value => update({ [tier]: { ...config[tier], minCents: value ?? 0 } })} />
          <Amount label={tiers[tier] + " max"} value={config[tier].maxCents}
            change={value => update({ [tier]: { ...config[tier], maxCents: value ?? 0 } })} />
        </div>)}
      </div>
      <small>Both limits are inclusive. Use the same amount for an exact price. The scan uses ask plus confirmed buyer fees.</small>
    </fieldset>
    <fieldset className="hockey-search-editor">
      <legend>Candidate thresholds · USD store credit</legend>
      <div className="comc-inventory-filters">
        <Amount label="Extra buyer cost per card" value={config.buyerFeeCents} optional change={buyerFeeCents => update({ buyerFeeCents })} />
        <Amount label="Selling fee (%)" value={config.sellingFeeBps} max={100} change={value => update({ sellingFeeBps: value ?? 0 })} />
        <Amount label="Minimum comps" value={config.minimumComps} whole min={1} max={1000} change={value => update({ minimumComps: value ?? 0 })} />
        <Amount label="Minimum profit" value={config.minimumProfitCents} change={value => update({ minimumProfitCents: value ?? 0 })} />
        <Amount label="Minimum ROI (%)" value={config.minimumRoiBps} max={10000} change={value => update({ minimumRoiBps: value ?? 0 })} />
        <Amount label="Lookback (days)" value={config.lookbackDays} whole min={1} max={365} change={value => update({ lookbackDays: value ?? 0 })} />
        <Amount label="Reuse sales (hours)" value={config.ttlHours} whole min={1} max={720} change={value => update({ ttlHours: value ?? 0 })} />
      </div>
      <small>Leave buyer cost blank to screen by ask alone and withhold profit estimates. Enter 0 only when no extra cost applies.
        Candidate thresholds flag opportunities without hiding eligible cards. Estimates exclude cash withdrawal fees.</small>
    </fieldset>
    <fieldset className="hockey-search-editor">
      <legend>Background refresh</legend>
      <label className="hockey-checkbox"><input type="checkbox" checked={config.discoveryEnabled}
        onChange={event => update({ discoveryEnabled: event.target.checked })} /> Enable discovery suggestions</label>
      <div className="comc-inventory-filters">
        <Amount label="Watchlist interval (hours)" whole optional min={1} max={168}
          value={config.scheduleHours} change={scheduleHours => update({ scheduleHours })} />
        <Amount label="Discovery interval (hours)" whole optional min={24} max={8760}
          value={config.discoveryHours} change={discoveryHours => update({ discoveryHours })} />
        <Amount label="Discovery card limit" whole min={1} max={100}
          value={config.discoveryLimit} change={value => update({ discoveryLimit: value ?? 0 })} />
      </div>
      <small>Leave an interval blank to turn off its schedule. Keep the Ubuntu desktop signed in as owner.
        Discovery checks untracked players in the lower price band without adding them. Schedule it at least 24 hours apart
        and at least four times the watchlist interval.</small>
    </fieldset>
  </>;
}

function Players({ players, change }: { players: Player[]; change: (players: Player[]) => void }) {
  const [filter, setFilter] = useState("");
  const [name, setName] = useState("");
  function update(index: number, patch: Partial<Player>) {
    change(players.map((player, i) => index === i ? { ...player, ...patch } : player));
  }
  const duplicate = players.some(p => [p.name, ...p.aliases].some(n =>
    n.trim().toLowerCase() === name.trim().toLowerCase()));
  const canAdd = name.trim() && !duplicate && players.length < 250;
  function add() {
    change([...players, {
      name: name.trim(), tier: "lower", enabled: true, aliases: [], minCents: null, maxCents: null,
      season: "", set: "", parallel: "", grade: "", rookie: false, auto: false, serial: false,
    }]);
    setFilter("");
    setName("");
  }
  return <fieldset className="hockey-search-editor">
    <legend>Players · {players.length} / 250</legend>
    <div className="hockey-search-url">
      <label>Find player or alias<input type="search" value={filter} onChange={e => setFilter(e.target.value)} /></label>
      <label>New player’s full name<input value={name} maxLength={100} onChange={e => setName(e.target.value)}
        onKeyDown={e => { if (e.key === "Enter") { e.preventDefault(); if (canAdd) add(); } }} /></label>
      <button type="button" disabled={!canAdd} onClick={add}>Add player</button>
    </div>
    {duplicate && <small role="alert">This name or alias is already on the watchlist.</small>}
    <small>Match by exact full name or alias. Blank overrides inherit the tier. Leave filters empty for all variants.</small>
    {players.map((player, i) => <div key={player.name}
      hidden={![player.name, ...player.aliases].some(n => n.toLowerCase().includes(filter.trim().toLowerCase()))}>
      <div className="hockey-inline-actions">
        <label className="hockey-checkbox"><input type="checkbox" checked={player.enabled}
          onChange={e => update(i, { enabled: e.target.checked })} />{player.name}</label>
        <select aria-label={player.name + " tier"} value={player.tier}
          onChange={e => update(i, { tier: e.target.value as Player["tier"] })}>
          <option value="superstar">Superstar</option><option value="lower">Lower tier</option>
        </select>
        <button type="button" onClick={() => change(players.filter((_, j) => i !== j))}>Remove</button>
      </div>
      <details>
        <summary>Aliases, USD overrides and filters</summary>
        <div className="comc-inventory-filters">
          <label>Aliases, comma separated<input defaultValue={player.aliases.join(", ")}
            onChange={e => update(i, { aliases: e.target.value.split(",").map(v => v.trim()).filter(Boolean) })} /></label>
          <Amount label="Min override" value={player.minCents} optional change={minCents => update(i, { minCents })} />
          <Amount label="Max override" value={player.maxCents} optional change={maxCents => update(i, { maxCents })} />
          {(["season", "set", "parallel", "grade"] as const).map((key, index) =>
            <label key={key}>{["Season", "Set", "Parallel", "Grade"][index]}
              <input value={player[key]} maxLength={100} placeholder={["2025-26", "Upper Deck Series 1", "Gold", "Raw or PSA 10"][index]}
                onChange={e => update(i, { [key]: e.target.value })} />
            </label>)}
        </div>
        <div className="hockey-inline-actions">
          {(["rookie", "auto", "serial"] as const).map((key, index) =>
            <label key={key} className="hockey-checkbox"><input type="checkbox" checked={player[key]}
              onChange={e => update(i, { [key]: e.target.checked })} />{["Rookie", "Autograph", "Serial numbered"][index]}</label>)}
        </div>
      </details>
    </div>)}
  </fieldset>;
}

export function ComcWatchlist({ transport, revision, visible, startUnavailableReason, validPageLimit, onStart, onViewSales }: {
  transport: HockeyTransport; revision: number; visible: boolean; startUnavailableReason?: string; validPageLimit: boolean;
  onStart: (scope: "watchlist" | "discovery") => void; onViewSales: (url: string) => void;
}) {
  const client = useMemo(() => new WatchlistClient(transport), [transport]);
  const [saved, setSaved] = useState<WatchConfig>();
  const [draft, setDraft] = useState<WatchConfig>();
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [reload, setReload] = useState(0);
  const [discovery, setDiscovery] = useState(false);
  const [formVersion, setFormVersion] = useState(0);
  function reset(config: WatchConfig) {
    setSaved(config);
    setDraft(config);
    setError("");
    setFormVersion(v => v + 1);
  }
  useEffect(() => {
    if (!visible || (draft && draft !== saved)) return;
    let active = true;
    setLoading(true);
    void client.load().then(
      config => { if (active) reset(config); },
      cause => { if (active) setError(searchError(cause, "Could not load the watchlist.")); },
    ).finally(() => { if (active) setLoading(false); });
    return () => { active = false; };
  }, [client, visible, reload]);
  async function save(config: WatchConfig) {
    setBusy(true);
    setError("");
    try { reset(await client.save(config)); }
    catch (cause) { setError(searchError(cause, "Could not save the watchlist.")); }
    finally { setBusy(false); }
  }
  function update(changes: Partial<WatchConfig>) {
    if (draft) setDraft({ ...draft, ...changes });
  }
  if (loading) return <p>Loading watchlist…</p>;
  if (!saved || !draft) return <p role="alert">{error} <button type="button" onClick={() => setReload(v => v + 1)}>Retry</button></p>;
  const dirty = draft !== saved;
  const blocked = !!startUnavailableReason || dirty || busy;
  const enabled = saved.players.filter(player => player.enabled).length;
  const range = (tier: "superstar" | "lower") =>
    [saved[tier].minCents, saved[tier].maxCents].map(n => comcDollars.format(n / 100)).join("–");
  return <>
    <section className="panel">
      <div className="comc-inventory-actions">
        <button type="button" disabled={blocked || !enabled || !validPageLimit}
          onClick={() => { setDiscovery(false); onStart("watchlist"); }}>Scan watchlist</button>
        {saved.discoveryEnabled && <button type="button" disabled={blocked}
          onClick={() => { setDiscovery(true); onStart("discovery"); }}>Scan discovery</button>}
        <small>{enabled} enabled · USD · Superstar {range("superstar")} · Lower tier {range("lower")}</small>
      </div>
      <p className="muted">Watchlist schedule {saved.scheduleHours ? `every ${saved.scheduleHours}h` : "off"} · Discovery {
        !saved.discoveryEnabled ? "off" : saved.discoveryHours ? `every ${saved.discoveryHours}h` : "manual"}</p>
      {saved.buyerFeeCents == null && <p className="muted">Screening by ask only. Confirm the extra buyer cost in settings to see profit and ROI.</p>}
      <details>
        <summary>Edit players, tiers, costs and schedules{dirty && " · Unsaved"}</summary>
        <form key={formVersion} onSubmit={event => { event.preventDefault(); void save(draft); }}>
          <fieldset disabled={busy} className="watch-editor">
            <Players players={draft.players} change={players => update({ players })} />
            <WatchSettings config={draft} update={update} />
            <div className="comc-inventory-actions">
              <button disabled={!dirty}>Save watchlist</button>
              <button type="button" disabled={!dirty} onClick={() => reset(saved)}>Discard edits</button>
              {dirty && <small>Changes apply to the next scan.</small>}
            </div>
          </fieldset>
        </form>
      </details>
      {error && <p role="alert">{error}</p>}
    </section>
    {visible && <ComcWatchResults client={client} revision={revision} discovery={discovery}
      onDiscovery={setDiscovery} onViewSales={onViewSales} />}
  </>;
}
