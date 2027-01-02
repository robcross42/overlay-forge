import { useEffect, useRef, useState, type ReactNode } from "react";
import { draftOf, kinds, save, statuses, timestamp, type Item, type Kind, type Submit, type Workspace } from "./model";

export function Dialog({ title, close, children, error }: {
  title: string; close: () => void; children: ReactNode; error: string;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const dialog = ref.current!;
    dialog.showModal();
    return () => dialog.close();
  }, []);
  return <dialog ref={ref} aria-label={title} onCancel={close} className="ev-dialog">
    <header className="row"><h2>{title}</h2><button onClick={close} aria-label="Close">×</button></header>
    {children}
    {error && <p role="alert" className="error">{error}</p>}
  </dialog>;
}

interface Editor {
  submit: Submit;
  close: () => void;
  busy: boolean;
}

export function WorkspaceForm({ workspace, submit, close, busy }: Editor & { workspace?: Workspace }) {
  const [title, setTitle] = useState(workspace?.title ?? "");
  const [shared, setShared] = useState(workspace?.shared ?? false);
  return <form onSubmit={async event => {
    event.preventDefault();
    if (await submit({ action: "workspace", id: workspace?.id, title, shared, archived: false })) close();
  }}>
    <label>Name<input autoFocus required maxLength={160} value={title} onChange={e => setTitle(e.target.value)} /></label>
    <label className="ev-check"><input type="checkbox" checked={shared} onChange={e => setShared(e.target.checked)} />
      Share this endeavour with approved board members</label>
    <small>Members see the name, items marked shared and the full discussion. They can add events and notices.
      Turning sharing back on restores that visibility.</small>
    <div className="ev-actions">
      <button className="ev-primary" disabled={busy || !title.trim()}>Save endeavour</button>
      {workspace && <button type="button" disabled={busy} onClick={async () => {
        if (await submit({ ...workspace, action: "workspace", archived: true })) close();
      }}>Archive</button>}
    </div>
  </form>;
}

function DateField({ label, value, change, required }: {
  label: string; value: string; change: (value: string) => void; required?: boolean;
}) {
  const [day, time = ""] = value.split("T");
  return <div className="ev-pair">
    <label>{label}<input type="date" value={day} required={required} onChange={e => {
      const next = e.target.value;
      change(next && time ? next + "T" + time : next);
    }} /></label>
    <label>Time · Toronto<input type="time" disabled={!day} value={time}
      onChange={e => change(e.target.value ? day + "T" + e.target.value : day)} /></label>
  </div>;
}

export interface Selection {
  item?: Item;
  kind: Kind;
  day?: string;
  title?: string;
}

export function ItemForm({ selection, spaces, current, admin, preview, busy, submit, close }: Editor & {
  selection: Selection; spaces: Workspace[]; current?: Workspace; admin: boolean; preview: boolean;
}) {
  const { item } = selection;
  const [id, setId] = useState(item?.workspace ?? current?.id ?? spaces[0]?.id);
  const workspace = spaces.find(space => space.id === id);
  const [draft, setDraft] = useState(() => {
    const initial = draftOf(item, selection.kind, selection.day);
    if (!admin) initial.shared = true;
    if (selection.title) initial.title = selection.title;
    return initial;
  });
  const contact = draft.kind === "contact";
  const locked = preview || (!admin && !!item);
  const dated = draft.kind === "notice" || draft.kind === "event";
  return <form onSubmit={async event => {
    event.preventDefault();
    if (!locked && workspace && await submit(save(id, draft, item))) close();
  }}>
    <fieldset disabled={locked || busy}>
      <div className="ev-pair">
        <label>Endeavour<select disabled={!!item} value={id} onChange={e => {
          setId(e.target.value);
          setDraft({ ...draft, shared: !admin });
        }}>{spaces.map(space => <option key={space.id} value={space.id}>{space.title}</option>)}</select></label>
        <label>Type<select disabled={!!item} value={draft.kind} onChange={e => {
          const kind = e.target.value as Kind;
          setDraft({ ...draft, kind, link: "", planned: kind === "contact" ? "" : draft.planned,
            due: kind === "contact" ? "" : draft.due, status: kind === "contact" ? "open" : draft.status });
        }}>{(Object.keys(kinds) as Kind[]).filter(kind => admin || item || kind === "event" || kind === "notice")
          .map(kind => <option key={kind} value={kind}>{kinds[kind]}</option>)}</select></label>
      </div>
      <label>{contact ? "Name" : "Title"}<input autoFocus required value={draft.title} maxLength={160}
        onChange={e => setDraft({ ...draft, title: e.target.value })} /></label>
      <label>{contact ? "Contact details" : "Next step or details"}<input value={draft.step} maxLength={500}
        onChange={e => setDraft({ ...draft, step: e.target.value })} /></label>
      {contact ? <label>Website<input type="url" placeholder="https://" maxLength={2048} value={draft.link}
        onChange={e => setDraft({ ...draft, link: e.target.value })} /></label> : <>
        <DateField label={dated ? "Date" : "Planned date"} value={draft.planned} required={dated}
          change={planned => setDraft({ ...draft, planned })} />
        {(admin || item?.due) && <DateField label="Deadline" value={draft.due} change={due => setDraft({ ...draft, due })} />}
        {(admin || item) && <label>Status<select value={draft.status}
          onChange={e => setDraft({ ...draft, status: e.target.value as Item["status"] })}>
          {Object.entries(statuses).map(([key, label]) => <option key={key} value={key}>{label}</option>)}
        </select></label>}
      </>}
      {admin && <>
        <label>Private notes · only you<textarea value={draft.notes} maxLength={4000}
          onChange={e => setDraft({ ...draft, notes: e.target.value })} /></label>
        {(workspace?.shared || draft.shared) && <label className="ev-check"><input type="checkbox" checked={draft.shared}
          onChange={e => setDraft({ ...draft, shared: e.target.checked })} />
          {workspace?.shared ? "Share all fields except private notes with board members" : "Share again if the endeavour is shared"}</label>}
      </>}
    </fieldset>
    {!admin && !item && <small>This calendar entry will be visible to everyone with board access.</small>}
    {item?.completed && <small>Completed {timestamp(item.completed)}</small>}
    {!locked && <button className="ev-primary" disabled={!workspace || busy || !draft.title.trim()}>Save {kinds[draft.kind].toLowerCase()}</button>}
  </form>;
}
