export const kinds = { task: "Task", milestone: "Milestone", event: "Event", notice: "Notice", contact: "Contact" };
export const statuses = { open: "Open", started: "In progress", waiting: "Waiting", done: "Done", canceled: "Canceled" };
export type Kind = keyof typeof kinds;
type Status = keyof typeof statuses;
export interface Workspace {
  id: string; title: string; shared: boolean; archived: boolean;
}
export interface Draft {
  kind: Kind; title: string; planned: string; due: string; step: string; link: string;
  notes?: string; status: Status; shared: boolean;
}
export interface Item extends Draft {
  id: string; workspace: string; revision?: number; completed: number | null; snoozed?: number | null;
}
export interface Snapshot {
  admin: boolean;
  workspaces: Workspace[];
  items: Item[];
  members?: { email: string; enabled: boolean }[];
  messages?: { id: number; workspace: string; author: string; body: string; sent: number }[];
}
type Version = Pick<Item, "id" | "revision">;
export type Command =
  | { action: "read" | "pending" }
  | { action: "grant"; email: string; enabled: boolean }
  | { action: "workspace"; id?: string; title: string; shared: boolean; archived: boolean }
  | { action: "save"; workspace: string; draft: Draft; existing?: Version }
  | { action: "post"; workspace: string; body: string }
  | { action: "snooze"; item: Version };
export type Submit = (command: Command) => Promise<boolean>;

export function draftOf(item?: Item, kind: Kind = "task", planned = ""): Draft {
  if (!item) return { kind, title: "", planned, due: "", step: "", link: "", notes: "", status: "open", shared: false };
  const { title, due, step, link, notes, status, shared } = item;
  return { kind: item.kind, title, planned: item.planned, due, step, link, notes: notes ?? "", status, shared };
}

export function save(workspace: string, draft: Draft, item?: Item): Command {
  return { action: "save", workspace, draft, existing: item && { id: item.id, revision: item.revision } };
}

const clock = new Intl.DateTimeFormat("sv-SE", {
  timeZone: "America/Toronto", year: "numeric", month: "2-digit", day: "2-digit",
  hour: "2-digit", minute: "2-digit", hourCycle: "h23",
});
export function toronto(date = new Date()) {
  return clock.format(date).replace(" ", "T");
}
export function dayLabel(value: string) {
  const [day, time] = value.split("T");
  const short = new Date(day + "T12:00Z").toLocaleDateString("en-CA", {
    timeZone: "UTC", month: "short", day: "numeric", year: "numeric",
  });
  return time ? short + " · " + time : short;
}
export function timestamp(seconds: number) {
  return dayLabel(toronto(new Date(seconds * 1000)));
}
export function offset(day: string, days: number, months = 0) {
  const date = new Date(day + "T12:00Z");
  date.setUTCMonth(date.getUTCMonth() + months);
  date.setUTCDate(date.getUTCDate() + days);
  return date.toISOString().slice(0, 10);
}
export function open(item: Item) {
  return item.status !== "done" && item.status !== "canceled";
}
export function scheduled(item: Item) {
  return [item.planned, item.due].filter(Boolean).sort()[0] ?? "";
}
export function order(a: Item, b: Item) {
  return (a.due || a.planned || "z").localeCompare(b.due || b.planned || "z")
    || scheduled(a).localeCompare(scheduled(b));
}
export function onDay(item: Item, day: string) {
  return item.planned.startsWith(day) || item.due.startsWith(day);
}
export function overdue(item: Item, now: string) {
  const end = item.due || item.planned;
  return open(item) && !!end && end < now.slice(0, end.length);
}
export function group(item: Item, now: string) {
  if (item.status === "done") return "Completed";
  if (item.status === "canceled") return "Canceled";
  if (overdue(item, now)) return "Overdue";
  const day = scheduled(item).slice(0, 10);
  const today = now.slice(0, 10);
  if (!day) return "No date";
  if (day <= today) return "Today";
  return day <= offset(today, 7) ? "Next 7 days" : "Later";
}
export function reminders(items: Item[], date: Date) {
  const now = toronto(date);
  return items.filter(item => {
    if (!open(item) || item.kind === "contact" || (item.snoozed ?? 0) * 1000 > date.getTime()) return false;
    const when = scheduled(item);
    // Surface today's deadlines before the cutoff, even if no earlier action date was entered.
    return !!when && (when <= now || (!!item.due && item.due.slice(0, 10) <= now.slice(0, 10)));
  }).sort(order);
}
