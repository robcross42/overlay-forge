import { dayLabel, offset, onDay, open, overdue, type Item } from "./model";

interface Props {
  items: Item[];
  now: string;
  selected: string;
  select: (date: string) => void;
  show: (item: Item, day: string) => void;
  add?: (date: string) => void;
}

export function Calendar({ items, now, selected, select, show, add }: Props) {
  const today = now.slice(0, 10);
  const month = selected.slice(0, 7);
  const start = month + "-01";
  const first = new Date(start + "T12:00Z");
  const weekday = first.getUTCDay();
  const days = new Date(offset(start, -1, 1) + "T12:00Z").getUTCDate();
  const appointments = items.filter(item => onDay(item, selected));
  return <section className="ev-card ev-calendar">
    <header className="row">
      <h2>{first.toLocaleDateString("en-CA", { month: "long", year: "numeric", timeZone: "UTC" })}</h2>
      <div className="ev-actions">
        <button onClick={() => select(today)}>Today</button>
        <button aria-label="Previous month" onClick={() => select(offset(start, 0, -1))}>‹</button>
        <button aria-label="Next month" onClick={() => select(offset(start, 0, 1))}>›</button>
      </div>
    </header>
    <div className="ev-grid">
      {["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"].map(name => <small key={name}>{name}</small>)}
      {Array.from({ length: Math.ceil((weekday + days) / 7) * 7 }, (_, index) => {
        const date = offset(start, index - weekday);
        const list = items.filter(item => onDay(item, date));
        return <div key={date} className="ev-day" data-outside={!date.startsWith(month)} data-selected={date === selected}>
          <button className="ev-date" aria-current={date === today ? "date" : undefined}
            aria-label={dayLabel(date) + ", " + list.length + " items"} onClick={() => select(date)}>
            <span>{Number(date.slice(-2))}</span>
            {!!list.length && <small>{list.length}</small>}
          </button>
          {list.slice(0, 2).map(item => <button className="ev-chip" key={item.id} title={item.title}
            data-tone={!open(item) ? "resolved" : overdue(item, now) ? "late" : item.kind}
            onClick={() => show(item, date)}>
            {item.status === "done" ? "✓ " : overdue(item, now) ? "! " : ""}{item.title}
          </button>)}
          {list.length > 2 && <button className="ev-more" onClick={() => select(date)}>+{list.length - 2} more</button>}
        </div>;
      })}
    </div>
    <div className="row ev-day-header">
      <h3>{dayLabel(selected)}</h3>
      {add && <button onClick={() => add(selected)}>+ Add on this day</button>}
    </div>
    {appointments.length ? appointments.map(item => <button className="ev-appointment" key={item.id} onClick={() => show(item, selected)}>
      <small>{item.due.startsWith(selected) ? "Due " + item.due.slice(11) : item.planned.slice(11) || "All day"}</small>
      {item.title}
    </button>) : <small>Nothing scheduled for this day.</small>}
  </section>;
}
