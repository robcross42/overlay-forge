import { useState } from "react";
import type { BrowserClient, BrowserSession } from "../browser/client";
import { Calendar } from "./Calendar";
import { Dialog, ItemForm, WorkspaceForm, type Selection } from "./Editors";
import { dayLabel, draftOf, group, kinds, open, order, overdue, reminders, save, scheduled, statuses,
  timestamp, toronto, type Item, type Snapshot, type Submit, type Workspace } from "./model";
import { useBoard } from "./useBoard";
import "./endeavours.css";

interface Props {
  client: BrowserClient;
  session: BrowserSession;
  visible: boolean;
  navigate: () => void;
}

const prompts = ["Ready for a next step?", "Still on your list", "A quick check-in", "What can you move forward?"];
const groups = ["Overdue", "Today", "Next 7 days", "Later", "No date", "Completed", "Canceled"];
type Editor = Selection | { kind: "workspace"; workspace?: Workspace } | { kind: "access" };

export function Endeavours({ client, session, visible, navigate }: Props) {
  const { data, error, refresh, submit, busy, now, active } = useBoard(client, session, visible);
  const [scope, setScope] = useState("");
  const [tab, setTab] = useState("Planner");
  const [filter, setFilter] = useState("Open");
  const [search, setSearch] = useState("");
  const [quick, setQuick] = useState("");
  const [editor, setEditor] = useState<Editor>();
  const [selected, setSelected] = useState(() => toronto().slice(0, 10));
  const admin = session.administrator;
  const preview = session.familyPreview;
  const clock = toronto(now);
  const due = data && admin ? reminders(data.items, now) : [];
  const prompt = prompts[Math.floor(now.getTime() / 3600000) % prompts.length];

  function switchScope(id: string) {
    setScope(id);
    setTab("Planner");
    setFilter("Open");
    setSearch("");
    setQuick("");
    setEditor(undefined);
  }
  function review() {
    switchScope("");
    setSelected(clock.slice(0, 10));
    navigate();
  }
  if (!visible) return active && due.length > 0 ? <button className="ev-reminder" onClick={review}>
    <strong>{prompt} · {due.length} outstanding</strong>
    <span>{due[0].title}{due[0].due && " · Due " + dayLabel(due[0].due)}</span>Review →
  </button> : null;

  if (!data || !data.messages) return <div className="panel">{error || "Opening Endeavours…"}
    {error && <button onClick={() => void refresh()}>Retry</button>}</div>;
  const spaces = data.workspaces.filter(space => !space.archived);
  const archived = data.workspaces.filter(space => space.archived);
  const current = spaces.find(space => space.id === scope);
  const items = data.items.filter(item => !current || item.workspace === current.id);
  const work = items.filter(item => item.kind !== "contact");
  const planned = work.filter(item => item.status !== "canceled").sort(order);
  const completed = planned.filter(item => item.status === "done");
  const contacts = items.filter(item => item.kind === "contact");
  const filtered = work.filter(item => {
    if (filter === "Open" && !open(item)) return false;
    if (filter === "History" && open(item)) return false;
    if (filter === "Milestones" && item.kind !== "milestone") return false;
    return [item.title, item.step, item.notes].join(" ").toLowerCase().includes(search.trim().toLowerCase());
  }).sort((a,b) => a.completed && b.completed ? b.completed - a.completed : order(a,b));
  const close = () => setEditor(undefined);
  const add = (day?: string) => setEditor({ kind: admin ? "task" : "event", day });
  const show = (item: Item, date = scheduled(item)) => {
    if (date) setSelected(date.slice(0, 10));
    setEditor({ kind: item.kind, item });
  };
  const changeWorkspace: Submit = async command => {
    if (command.action !== "workspace") return false;
    if (!await submit(command)) return false;
    switchScope(command.archived ? "" : command.id ?? "");
    return true;
  };
  const isShared = (item: Item) => item.shared && spaces.some(space => space.id === item.workspace && space.shared);
  const canAdd = spaces.length > 0 && !preview;
  return <div className="ev">
    <header className="row ev-head">
      <div><p className="eyebrow">ENDEAVOURS</p><h1>{current?.title ?? "All endeavours"}</h1></div>
      <div className="ev-actions">
        {!!spaces.length && <select value={current?.id ?? ""} aria-label="Choose endeavour" onChange={e => switchScope(e.target.value)}>
          <option value="">All endeavours</option>
          {spaces.map(space => <option key={space.id} value={space.id}>{space.title}</option>)}
        </select>}
        {admin && <>
          {current && <button onClick={() => setEditor({ kind: "workspace", workspace: current })}>Manage</button>}
          <button onClick={() => setEditor({ kind: "access" })}>Family access</button>
          {!!spaces.length && <button onClick={() => setEditor({ kind: "workspace" })}>+ Endeavour</button>}
        </>}
      </div>
    </header>
    {error && !editor && <p role="alert" className="error">{error} <button onClick={() => void refresh()}>Refresh</button></p>}
    {!spaces.length ? <section className="ev-card ev-start">
      <h2>{admin ? "Create your first endeavour" : "No shared endeavours yet"}</h2>
      {admin && <><p>Start with a name. Add tasks as you think of them and choose what to share later.</p>
        <button className="ev-primary" onClick={() => setEditor({ kind: "workspace" })}>+ New endeavour</button></>}
    </section> : <>
      <div className="ev-progress">
        <progress max={planned.length || 1} value={completed.length} aria-label="Completed items" />
        <span>{completed.length} of {planned.length} complete</span>
        {current && <small>{current.shared ? "Shared endeavour" : "Private endeavour"}</small>}
        <small>Toronto time</small>
      </div>
      {admin && active && due.length > 0 && <div className="ev-digest" role="status">
        <button onClick={review}><strong>{prompt} · {due.length} outstanding across all endeavours</strong> View all →</button>
        <div>{due.map(item => <button key={item.id} onClick={() => show(item)}>
          {overdue(item, clock) ? "Overdue · " : ""}{item.title}{item.due && " · Due " + dayLabel(item.due)}
        </button>)}</div>
      </div>}
      {!current && <div className="ev-spaces">{spaces.map(space => {
        const entries = data.items.filter(item => item.workspace === space.id && item.kind !== "contact" && item.status !== "canceled");
        return <button key={space.id} onClick={() => switchScope(space.id)}><strong>{space.title}</strong>
          <small>{entries.filter(item => !open(item)).length}/{entries.length} complete · {space.shared ? "Shared" : "Private"}</small></button>;
      })}</div>}
      <div className="row ev-tabs">
        <div className="ev-actions">{["Planner", "Contacts", "Discussion"].map(name =>
          <button key={name} aria-pressed={name === tab} onClick={() => setTab(name)}>{name}</button>)}</div>
        <button disabled={busy} onClick={() => void refresh()}>Refresh</button>
      </div>
      {tab === "Planner" && <>
        {canAdd && <form className="ev-capture" onSubmit={async event => {
          event.preventDefault();
          if (!admin) { add(selected); return; }
          if (!quick.trim()) return;
          if (!current && spaces.length > 1) {
            setEditor({ kind: "task", title: quick });
            return;
          }
          if (await submit(save(current?.id ?? spaces[0].id, { ...draftOf(), title: quick }))) setQuick("");
        }}>
          {admin && <input aria-label="Quick task" placeholder="Capture a task… add a date later" maxLength={160}
            disabled={busy} value={quick} onChange={e => setQuick(e.target.value)} />}
          <button className="ev-primary" disabled={busy || (admin && !quick.trim())}>{admin ? "+ Task" : "+ Event or notice"}</button>
          {admin && <button type="button" onClick={() => setEditor({ kind: "task", title: quick })}>Add with details</button>}
        </form>}
        <div className="ev-columns">
          <Calendar items={planned} selected={selected} now={clock}
            select={setSelected} show={show} add={canAdd ? add : undefined} />
          <section className="ev-card ev-upcoming">
            <div className="row"><h2>{filter === "Open" ? "Upcoming" : filter}</h2>
              <select aria-label="List filter" value={filter} onChange={e => setFilter(e.target.value)}>
                {["Open", "Milestones", "History", "All items"].map(value => <option key={value}>{value}</option>)}
              </select></div>
            <input type="search" value={search} onChange={e => setSearch(e.target.value)} placeholder="Search this list" aria-label="Search this list" />
            {!filtered.length && <p className="muted">{search ? "No matches." : "Nothing here yet."}</p>}
            {groups.map(name => {
              const rows = filtered.filter(item => group(item, clock) === name);
              return rows.length ? <section key={name}>
                <h3 data-tone={name === "Overdue" ? "late" : ""}>{name} · {rows.length}</h3>
                {rows.map(item => <article key={item.id}>
                  <button className="ev-summary" onClick={() => show(item)}>
                    <small>{!current && spaces.find(space => space.id === item.workspace)?.title + " · "}
                      {kinds[item.kind]} · {statuses[item.status]}{admin && (isShared(item) ? " · Shared" : " · Private")}</small>
                    <strong>{item.title}</strong>
                    {item.step && <span>{item.step}</span>}
                    {item.planned && <small>Planned {dayLabel(item.planned)}</small>}
                    {item.due && <small>Due {dayLabel(item.due)}</small>}
                    {item.completed && <small>Completed {timestamp(item.completed)}</small>}
                    {!!item.snoozed && item.snoozed * 1000 > now.getTime() && <small>Snoozed until {timestamp(item.snoozed)}</small>}
                  </button>
                  {admin && <div className="ev-actions">
                    <button disabled={busy} onClick={() => void submit(save(item.workspace,
                      { ...draftOf(item), status: open(item) ? "done" : "open" }, item))}>{open(item) ? "✓ Done" : "Reopen"}</button>
                    {open(item) && !!scheduled(item) && <button disabled={busy} onClick={() => void submit({
                      action: "snooze", item: { id: item.id, revision: item.revision },
                    })}>Snooze 1h</button>}
                    <button onClick={() => show(item)}>Edit</button>
                  </div>}
                </article>)}
              </section> : null;
            })}
          </section>
        </div>
      </>}
      {tab === "Contacts" && <section className="ev-card">
        <header className="row"><h2>Contacts & links</h2>
          {admin && <button onClick={() => setEditor({ kind: "contact" })}>+ Contact</button>}</header>
        {!contacts.length && <p className="muted">No contacts yet.</p>}
        {contacts.map(item => <article className="row" key={item.id}><div>
          <strong>{item.title}</strong> {admin && <small>{isShared(item) ? "Shared" : "Private"}</small>}
          <p>{item.step}</p>
          {item.link && <a href={item.link} target="_blank" rel="noopener noreferrer">{item.link}</a>}
        </div>{admin && <button onClick={() => show(item)}>Edit</button>}</article>)}
      </section>}
      {tab === "Discussion" && (current?.shared ?
        <Discussion key={current.id} data={data} current={current} submit={submit} busy={busy} preview={preview} />
        : <p className="ev-card">{current ? "Enable sharing in Manage to start a family discussion." : "Choose a shared endeavour to open its discussion."}</p>)}
    </>}
    {!!archived.length && <details className="ev-card"><summary>Archived endeavours ({archived.length})</summary>
      {archived.map(space => <article className="row" key={space.id}>{space.title}
        <button disabled={busy} onClick={() => void changeWorkspace({ ...space, action: "workspace", archived: false })}>
          Restore {space.shared ? "with sharing" : ""}</button></article>)}</details>}
    {editor && (admin || !("item" in editor) || !editor.item || data.items.some(item => item.id === editor.item?.id)) && <Dialog title={editor.kind === "workspace" ? editor.workspace ? "Manage endeavour" : "New endeavour"
      : editor.kind === "access" ? "Family access" : editor.item ? kinds[editor.kind] : "Add item"} close={close} error={error}>
      {editor.kind === "workspace" ? <WorkspaceForm workspace={editor.workspace} submit={changeWorkspace} busy={busy} close={close} />
        : editor.kind === "access" ? <>
          <p>Choose who can see shared endeavours, shared items and their discussions. Members can post messages and add calendar entries.</p>
          {!data.members?.length && <p className="muted">No other Google accounts approved on this server.</p>}
          {data.members?.map(member => <label className="ev-check" key={member.email}>
            <input type="checkbox" checked={member.enabled} disabled={busy} onChange={() => void submit({
              action: "grant", email: member.email, enabled: !member.enabled,
            })} />{member.email}</label>)}
        </> : <ItemForm selection={editor} spaces={spaces} current={current} admin={admin} preview={preview} busy={busy}
          submit={submit} close={() => { if (editor.title) setQuick(""); close(); }} />}
    </Dialog>}
  </div>;
}

function Discussion({ data, current, submit, busy, preview }: {
  data: Snapshot; current: Workspace; submit: Submit; busy: boolean; preview: boolean;
}) {
  const [body, setBody] = useState("");
  const thread = data.messages?.filter(message => message.workspace === current.id) ?? [];
  return <section className="ev-card">
    <h2>Family discussion</h2>
    <p className="muted">Everyone with board access can read this thread. Newest messages appear first.</p>
    {!preview && <form onSubmit={async event => {
      event.preventDefault();
      if (await submit({ action: "post", workspace: current.id, body })) setBody("");
    }}>
      <textarea aria-label="Message" placeholder="Share an update…" disabled={busy} value={body} maxLength={2000}
        onChange={e => setBody(e.target.value)} />
      <button className="ev-primary" disabled={busy || !body.trim()}>Send</button>
    </form>}
    {!thread.length && <p>No messages yet.</p>}
    {thread.reverse().map(message => <article key={message.id}><strong>{message.author}</strong> <small>{timestamp(message.sent)}</small>
      <p className="prompt-text">{message.body}</p></article>)}
  </section>;
}
