import type { HockeyTransport } from "./hockeyTransport";
import { useEffect, useState } from "react";
import {
  describeCriteria, hockeyYears, newSearchCriteria, searchError, setLabel, useIndexedSets,
  type SearchCriteria, type SearchProfile, type SearchSelection,
} from "./comcSearch";

type CriteriaFlag = Exclude<keyof SearchCriteria, "year" | "set">;

function SearchCheckbox({ checked, onChange, children }: {
  checked: boolean;
  onChange: (value: boolean) => void;
  children: string;
}) {
  return <label className="hockey-checkbox">
    <input type="checkbox" checked={checked} onChange={event => onChange(event.target.checked)} />
    {children}
  </label>;
}

export function ComcSearchPanel({ transport, revision, requestedCriteria, canStart, pageLimit, activityValid, onStart, onViewResults }: {
  transport: HockeyTransport;
  revision: number;
  requestedCriteria?: SearchCriteria;
  canStart: boolean;
  pageLimit: number | null;
  activityValid: boolean;
  onStart: (selection: SearchSelection) => void;
  onViewResults: (criteria: SearchCriteria) => void;
}) {
  const [criteria, setCriteria] = useState(() => newSearchCriteria());
  const [profiles, setProfiles] = useState<SearchProfile[]>();
  const [selected, setSelected] = useState<number[]>([]);
  const [editing, setEditing] = useState<number>();
  const [name, setName] = useState("");
  const [url, setUrl] = useState("");
  const [includeCurrent, setIncludeCurrent] = useState(true);
  const [includeBroad, setIncludeBroad] = useState(false);
  const [profileRevision, setProfileRevision] = useState(0);
  const [loadError, setLoadError] = useState("");
  const [actionError, setActionError] = useState("");
  const [busy, setBusy] = useState(false);

  const { sets, error: setsError } = useIndexedSets(transport, criteria.year, true, revision);

  useEffect(() => {
    let active = true;
    setLoadError("");
    void transport.command<SearchProfile[]>("hockey_search_profiles").then(
      result => { if (active) setProfiles(result); },
      cause => { if (active) setLoadError(searchError(cause, "Could not load saved searches.")); },
    );
    return () => { active = false; };
  }, [transport, profileRevision]);

  useEffect(() => {
    if (!requestedCriteria) return;
    setCriteria(requestedCriteria);
    setSelected([]);
    setEditing(undefined);
    setName("");
    setUrl("");
    setIncludeCurrent(true);
    setIncludeBroad(false);
    setActionError("");
  }, [requestedCriteria]);

  function flag(key: CriteriaFlag, value: boolean) {
    setCriteria(previous => ({ ...previous, [key]: value }));
  }

  function resetEditor() {
    setEditing(undefined);
    setCriteria(newSearchCriteria());
    setName("");
    setUrl("");
    setActionError("");
  }

  function edit(profile: SearchProfile) {
    setEditing(profile.id);
    setName(profile.name);
    setCriteria(profile.criteria);
    setUrl("");
    setActionError("");
  }

  async function save() {
    setBusy(true);
    setActionError("");
    try {
      const profile = await transport.command<SearchProfile>("hockey_search_save", {
        id: editing ?? null, name: name.trim(), criteria,
      });
      setProfiles(previous => [...(previous ?? []).filter(item => item.id !== profile.id), profile]
        .sort((a, b) => a.name.localeCompare(b.name)));
      setSelected(previous => previous.includes(profile.id) ? previous : [...previous, profile.id]);
      setEditing(profile.id);
      setName(profile.name);
      setCriteria(profile.criteria);
      setIncludeCurrent(false);
    } catch (cause) {
      setActionError(searchError(cause, "Could not save this search."));
    } finally {
      setBusy(false);
    }
  }

  async function remove(profile: SearchProfile) {
    setBusy(true);
    setActionError("");
    try {
      await transport.command("hockey_search_delete", { id: profile.id });
      setProfiles(previous => previous?.filter(item => item.id !== profile.id));
      setSelected(previous => previous.filter(id => id !== profile.id));
      if (editing === profile.id) resetEditor();
    } catch (cause) {
      setActionError(searchError(cause, "Could not delete this search."));
    } finally {
      setBusy(false);
    }
  }

  async function importUrl() {
    setBusy(true);
    setActionError("");
    try {
      const imported = await transport.command<SearchCriteria>("hockey_search_parse", { url: url.trim() });
      setCriteria(imported);
      setUrl("");
      setIncludeCurrent(true);
    } catch (cause) {
      setActionError(searchError(cause, "Could not read this COMC search URL."));
    } finally {
      setBusy(false);
    }
  }

  const pendingUrl = url.trim().length > 0;
  const canRun = canStart && pageLimit !== null && activityValid && !busy && !pendingUrl && (includeCurrent || selected.length > 0);

  return <section className="panel hockey-search-panel" aria-labelledby="hockey-targeted-scans">
    <h2 id="hockey-targeted-scans">Targeted scans</h2>

    <h3>Saved searches</h3>
    {loadError && <p role="alert">{loadError} <button type="button" onClick={() => setProfileRevision(value => value + 1)}>Retry</button></p>}
    {!profiles && !loadError && <p role="status">Loading saved searches…</p>}
    {profiles?.length === 0 && <p className="muted">Save a search below to run it again.</p>}
    {profiles && profiles.length > 0 && <ul className="hockey-saved-searches">
      {profiles.map(profile => <li key={profile.id}>
        <label className="hockey-checkbox">
          <input type="checkbox" checked={selected.includes(profile.id)} onChange={event => setSelected(previous =>
            event.target.checked ? [...previous, profile.id] : previous.filter(id => id !== profile.id))} />
          <span><strong>{profile.name}</strong><small>{describeCriteria(profile.criteria)}</small></span>
        </label>
        <div className="hockey-inline-actions">
          <button type="button" onClick={() => onViewResults(profile.criteria)}>View results</button>
          <button type="button" disabled={busy} onClick={() => edit(profile)}>Edit</button>
          <button type="button" disabled={busy} onClick={() => void remove(profile)}>Delete</button>
        </div>
      </li>)}
    </ul>}

    <fieldset className="hockey-search-editor" disabled={busy}>
      <legend>{editing === undefined ? "Create a search" : "Edit saved search"}</legend>
      <div className="hockey-search-url">
        <label>COMC search URL
          <input type="url" maxLength={2048} value={url} onChange={event => setUrl(event.target.value)}
            placeholder="https://www.comc.com/Cards/Hockey/2026…" />
        </label>
        <button type="button" disabled={!url.trim()} onClick={() => void importUrl()}>Use URL</button>
      </div>
      {pendingUrl && <small>Use URL or clear it before saving or running a scan.</small>}
      <div className="comc-inventory-filters">
        <label>Year
          <select value={criteria.year ?? ""} onChange={event => setCriteria(previous => ({
            ...previous, year: event.target.value ? Number(event.target.value) : null, set: null,
          }))}>
            <option value="">2020 onward</option>
            {hockeyYears.map(year => <option key={year} value={year}>{year}</option>)}
          </select>
        </label>
        <label>Product
          <select disabled={criteria.year === null} value={criteria.set ?? ""} onChange={event =>
            setCriteria(previous => ({ ...previous, set: event.target.value || null }))}>
            <option value="">All products</option>
            {criteria.set && !sets?.some(set => set.path === criteria.set) &&
              <option value={criteria.set}>{setLabel(criteria.set)}</option>}
            {sets?.map(set => <option key={set.path} value={set.path}>{set.name} ({set.count.toLocaleString()})</option>)}
          </select>
        </label>
      </div>
      {setsError && <p role="alert">{setsError}</p>}
      {criteria.year !== null && !sets && !setsError && <small role="status">Loading indexed products…</small>}
      <div className="hockey-filter-groups">
        <fieldset>
          <legend>Attributes</legend>
          <SearchCheckbox checked={criteria.autographed} onChange={value => flag("autographed", value)}>Autographed</SearchCheckbox>
          <SearchCheckbox checked={criteria.rookieCard} onChange={value => flag("rookieCard", value)}>Rookie Card</SearchCheckbox>
          <SearchCheckbox checked={criteria.serialNumbered} onChange={value => flag("serialNumbered", value)}>Serial Numbered</SearchCheckbox>
          <label className="hockey-match-select">
            Match selected attributes
            <select value={criteria.matchAll ? "all" : "any"} onChange={event => flag("matchAll", event.target.value === "all")}>
              <option value="any">Match any</option>
              <option value="all">Match all</option>
            </select>
          </label>
        </fieldset>
        <fieldset>
          <legend>Availability</legend>
          <SearchCheckbox checked={criteria.available} onChange={value => flag("available", value)}>Available</SearchCheckbox>
          <SearchCheckbox checked={criteria.onSale} onChange={value => flag("onSale", value)}>On Sale</SearchCheckbox>
        </fieldset>
        <fieldset>
          <legend>Listing format</legend>
          <SearchCheckbox checked={criteria.auction} onChange={value => flag("auction", value)}>Auction</SearchCheckbox>
          <SearchCheckbox checked={criteria.buyNow} onChange={value => flag("buyNow", value)}>Buy Now</SearchCheckbox>
        </fieldset>
      </div>
      <small>Available includes On Sale listings. Searches use Buy Now unless Auction is selected explicitly.</small>
      <div className="hockey-search-url">
        <label>Search name
          <input maxLength={100} value={name} onChange={event => setName(event.target.value)} placeholder="2026 rookies" />
        </label>
        <button type="button" disabled={pendingUrl || !name.trim() || !profiles} onClick={() => void save()}>
          {editing === undefined ? "Save search" : "Save changes"}
        </button>
        {editing !== undefined && <button type="button" onClick={resetEditor}>New search</button>}
        <button type="button" disabled={pendingUrl} onClick={() => onViewResults(criteria)}>View results</button>
      </div>
    </fieldset>
    {actionError && <p role="alert">{actionError}</p>}
    <div className="hockey-search-run">
      <SearchCheckbox checked={includeCurrent} onChange={setIncludeCurrent}>Include the search in the editor</SearchCheckbox>
      <SearchCheckbox checked={includeBroad} onChange={setIncludeBroad}>Include overall sync and owned inventory</SearchCheckbox>
      <small>Each search uses its own checkpoint and the shared discovery page limit{pageLimit !== null ? ` of ${pageLimit} pages` : ""}. Saved sales history is shared.</small>
      <div className="comc-inventory-actions">
        <button type="button" disabled={!canRun} onClick={() => onStart({
          profileIds: selected,
          criteria: includeCurrent ? criteria : undefined,
          includeBroad,
        })}>{includeBroad ? "Sync overall and selected searches" : "Run targeted scan"}</button>
        {!canStart && <span className="muted">Finish or resume the current sync to start a new scan.</span>}
        {canStart && pageLimit === null && <span className="muted">Choose a page limit from 1 to 100 above.</span>}
        {canStart && !activityValid && <span className="muted">Correct the activity settings above.</span>}
      </div>
    </div>
  </section>;
}
