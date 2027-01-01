import type { HockeyTransport } from "./hockeyTransport";
import { useEffect, useState } from "react";
import {
  describeCriteria, hockeyYears, newSearchCriteria, searchError, setLabel, useIndexedSets,
  type SearchCollection, type SearchCriteria, type SearchProfile, type SearchResultTarget, type SearchSelection,
} from "./comcSearch";

type CriteriaFlag = Exclude<keyof SearchCriteria, "year" | "set">;
type CollectionDraft = { id?: number; name: string; profileIds: number[] };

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

export function ComcSearchPanel({ transport, revision, requestedSearch, startUnavailableReason, pageLimit, activityValid, onStart, onViewResults }: {
  transport: HockeyTransport;
  revision: number;
  requestedSearch?: SearchResultTarget;
  startUnavailableReason?: string;
  pageLimit: number | null;
  activityValid: boolean;
  onStart: (selection: SearchSelection) => void;
  onViewResults: (target: SearchResultTarget) => void;
}) {
  const [criteria, setCriteria] = useState(() => newSearchCriteria());
  const [profiles, setProfiles] = useState<SearchProfile[]>();
  const [selected, setSelected] = useState<number[]>([]);
  const [collections, setCollections] = useState<SearchCollection[]>();
  const [selectedCollections, setSelectedCollections] = useState<number[]>([]);
  const [collectionDraft, setCollectionDraft] = useState<CollectionDraft>();
  const [collectionError, setCollectionError] = useState("");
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
    void Promise.all([
      transport.command<SearchProfile[]>("hockey_search_profiles"),
      transport.command<SearchCollection[]>("hockey_search_collections"),
    ]).then(([saved, groups]) => {
      if (!active) return;
      setProfiles(saved);
      setCollections(groups);
      setSelected(previous => previous.filter(id => saved.some(profile => profile.id === id)));
      setSelectedCollections(previous => previous.filter(id => groups.some(group => group.id === id && group.profileIds.length > 0)));
    }, cause => { if (active) setLoadError(searchError(cause, "Could not load saved searches and collections.")); });
    return () => { active = false; };
  }, [transport, profileRevision]);

  useEffect(() => {
    if (!requestedSearch) return;
    setSelected([]);
    if ("criteria" in requestedSearch) {
      setCriteria(requestedSearch.criteria);
      setSelectedCollections([]);
      setIncludeCurrent(true);
    } else {
      setSelectedCollections([requestedSearch.collection.id]);
      setIncludeCurrent(false);
    }
    setCollectionDraft(undefined);
    setCollectionError("");
    setEditing(undefined);
    setName("");
    setUrl("");
    setIncludeBroad(false);
    setActionError("");
  }, [requestedSearch]);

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
      const updatedCollections = collections?.map(collection => ({
        ...collection, profileIds: collection.profileIds.filter(id => id !== profile.id),
      }));
      setCollections(updatedCollections);
      setSelectedCollections(previous => previous.filter(id => updatedCollections?.some(group => group.id === id && group.profileIds.length > 0)));
      setCollectionDraft(previous => previous && ({ ...previous, profileIds: previous.profileIds.filter(id => id !== profile.id) }));
      if (editing === profile.id) resetEditor();
    } catch (cause) {
      setActionError(searchError(cause, "Could not delete this search."));
    } finally {
      setBusy(false);
    }
  }

  function selectCollection(collection: SearchCollection, checked: boolean) {
    setSelectedCollections(previous => checked ? [...previous, collection.id] : previous.filter(id => id !== collection.id));
    if (checked) setIncludeCurrent(false);
  }

  async function saveCollection() {
    if (!collectionDraft) return;
    setBusy(true);
    setCollectionError("");
    try {
      const group = await transport.command<SearchCollection>("hockey_search_save_collection", {
        id: collectionDraft.id ?? null,
        name: collectionDraft.name.trim(),
        profileIds: collectionDraft.profileIds,
      });
      setCollections(previous => [...(previous ?? []).filter(item => item.id !== group.id), group]
        .sort((a, b) => a.name.localeCompare(b.name)));
      setSelectedCollections(previous => previous.includes(group.id) ? previous : [...previous, group.id]);
      setSelected(previous => previous.filter(id => !group.profileIds.includes(id)));
      setIncludeCurrent(false);
      setCollectionDraft(undefined);
    } catch (cause) {
      setCollectionError(searchError(cause, "Could not save this scan collection."));
    } finally {
      setBusy(false);
    }
  }

  async function deleteCollection(group: SearchCollection) {
    setBusy(true);
    setCollectionError("");
    try {
      await transport.command("hockey_search_delete_collection", { id: group.id });
      setCollections(previous => previous?.filter(item => item.id !== group.id));
      setSelectedCollections(previous => previous.filter(id => id !== group.id));
      if (collectionDraft?.id === group.id) setCollectionDraft(undefined);
    } catch (cause) {
      setCollectionError(searchError(cause, "Could not delete this scan collection."));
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
  const savedRunUnavailableReason = [
    startUnavailableReason,
    pageLimit === null ? "Choose a page limit from 1 to 100 above." : undefined,
    !activityValid ? "Correct the activity settings above." : undefined,
    busy ? "Waiting for the search changes to save…" : undefined,
  ].find(Boolean);
  const runUnavailableReason = [
    savedRunUnavailableReason,
    pendingUrl ? "Apply or clear the COMC search URL before running." : undefined,
    collectionDraft ? "Save or cancel the collection edit before running." : undefined,
    !includeCurrent && selected.length === 0 && selectedCollections.length === 0 ? "Select a saved search or collection." : undefined,
  ].find(Boolean);
  const canRun = !runUnavailableReason;
  const runLabel = includeBroad ? "Sync overall and selected searches" : "Run targeted scan";
  function run() {
    onStart({
      profileIds: selected,
      collectionIds: selectedCollections.length > 0 ? selectedCollections : undefined,
      criteria: includeCurrent ? criteria : undefined,
      includeBroad,
    });
  }

  return <section className="panel hockey-search-panel" aria-labelledby="hockey-targeted-scans">
    <h2 id="hockey-targeted-scans">Targeted scans</h2>

    <h3>Scan collections</h3>
    {loadError && <p role="alert">{loadError} <button type="button" onClick={() => setProfileRevision(value => value + 1)}>Retry</button></p>}
    {(!profiles || !collections) && !loadError && <p role="status">Loading saved searches and collections…</p>}
    {collections?.length === 0 && <p className="muted">Group saved searches to run them together.</p>}
    {collections && collections.length > 0 && <ul className="hockey-saved-searches">
      {collections.map(group => <li key={group.id}>
        <label className="hockey-checkbox">
          <input type="checkbox" checked={selectedCollections.includes(group.id)} disabled={group.profileIds.length === 0}
            onChange={event => selectCollection(group, event.target.checked)} />
          <span><strong>{group.name}</strong><small>{group.profileIds.length} saved {group.profileIds.length === 1 ? "search" : "searches"}</small></span>
        </label>
        <div className="hockey-inline-actions">
          <button type="button" disabled={group.profileIds.length === 0} onClick={() => onViewResults({ collection: group })}>View results</button>
          <button type="button" disabled={busy} onClick={() => setCollectionDraft({ ...group, profileIds: [...group.profileIds] })}>Edit</button>
          <button type="button" disabled={busy} onClick={() => void deleteCollection(group)}>Delete</button>
        </div>
      </li>)}
    </ul>}
    <div className="comc-inventory-actions">
      <button type="button" disabled={busy || !profiles?.length || !collections}
        onClick={() => setCollectionDraft({ name: "", profileIds: [...selected] })}>New collection</button>
      {selectedCollections.length > 0 && <button type="button" disabled={!canRun} onClick={run}>{runLabel}</button>}
    </div>
    {selectedCollections.length > 0 && runUnavailableReason && <p className="muted" role="status">{runUnavailableReason}</p>}
    {collectionDraft && <fieldset className="hockey-search-editor" disabled={busy}>
      <legend>{collectionDraft.id === undefined ? "Create collection" : "Edit collection"}</legend>
      <label>Collection name
        <input maxLength={120} value={collectionDraft.name} onChange={event => setCollectionDraft({ ...collectionDraft, name: event.target.value })} placeholder="Young Guns" />
      </label>
      <div className="hockey-inline-actions">
        <button type="button" onClick={() => setCollectionDraft({ ...collectionDraft, profileIds: profiles?.map(profile => profile.id) ?? [] })}>Select all searches</button>
        <button type="button" onClick={() => setCollectionDraft({ ...collectionDraft, profileIds: [] })}>Clear selection</button>
      </div>
      <div className="hockey-collection-members" role="group" aria-label="Collection searches">
        {profiles?.map(profile => <label key={profile.id} className="hockey-checkbox">
          <input type="checkbox" checked={collectionDraft.profileIds.includes(profile.id)} onChange={event => setCollectionDraft({
            ...collectionDraft,
            profileIds: event.target.checked ? [...collectionDraft.profileIds, profile.id] : collectionDraft.profileIds.filter(id => id !== profile.id),
          })} />
          {profile.name}
        </label>)}
      </div>
      <div className="hockey-inline-actions">
        <button type="button" disabled={!collectionDraft.name.trim() || collectionDraft.profileIds.length === 0} onClick={() => void saveCollection()}>Save collection</button>
        <button type="button" onClick={() => setCollectionDraft(undefined)}>Cancel</button>
      </div>
    </fieldset>}
    {collectionError && <p role="alert">{collectionError}</p>}
    <h3>Saved searches</h3>
    {profiles?.length === 0 && <p className="muted">Save a search below to run it again.</p>}
    {profiles && profiles.length > 0 && <ul className="hockey-saved-searches">
      {profiles.map(profile => <li key={profile.id}>
        <label className="hockey-checkbox">
          <input type="checkbox" checked={selected.includes(profile.id)} onChange={event => setSelected(previous =>
            event.target.checked ? [...previous, profile.id] : previous.filter(id => id !== profile.id))} />
          <span><strong>{profile.name}</strong><small>{describeCriteria(profile.criteria)}</small></span>
        </label>
        <div className="hockey-inline-actions">
          <button type="button" disabled={!!savedRunUnavailableReason} title={savedRunUnavailableReason}
            onClick={() => onStart({ profileIds: [profile.id], includeBroad: false })}>Run scan</button>
          <button type="button" onClick={() => onViewResults({ criteria: profile.criteria })}>View results</button>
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
        <button type="button" disabled={pendingUrl} onClick={() => onViewResults({ criteria })}>View results</button>
      </div>
    </fieldset>
    {actionError && <p role="alert">{actionError}</p>}
    <div className="hockey-search-run">
      <SearchCheckbox checked={includeCurrent} onChange={setIncludeCurrent}>Include the search in the editor</SearchCheckbox>
      <SearchCheckbox checked={includeBroad} onChange={setIncludeBroad}>Include overall sync and owned inventory</SearchCheckbox>
      <small>Each search uses its own checkpoint and the shared discovery page limit{pageLimit !== null ? ` of ${pageLimit} pages` : ""}. Saved sales history is shared.</small>
      <div className="comc-inventory-actions">
        <button type="button" disabled={!canRun} onClick={run}>{runLabel}</button>
        {runUnavailableReason && <span className="muted">{runUnavailableReason}</span>}
      </div>
    </div>
  </section>;
}
