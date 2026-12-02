import type { ChatgptConnection } from "../ai/hub";
import { AdminHome, type AdminTiles } from "./AdminHome";
import { githubTileStatus, type GitHubStatus } from "./GitHubRepositories";
import type { GoogleSession } from "./GoogleSession";
import type { AppPage } from "./AppShell";
import type { WatchStatus } from "./NativeComcWatch";

function chatgptStatus(connection?: ChatgptConnection | null): NonNullable<AdminTiles["chatgpt"]> {
  if (!connection) return { status: "Checking connection…", tone: "attention" };
  const { state, accountLabel, detail } = connection;
  if (state === "failed") return { status: "Problem", tone: "problem", detail };
  if (["connected", "verified", "verifying", "stopping"].includes(state)) {
    return { status: "Connected", tone: "connected", detail: accountLabel || detail };
  }
  const status = state === "authorizing" ? "Signing in…"
    : state === "limited" ? "Limited access" : "Not connected";
  return { status, tone: "attention", detail };
}

function comcStatus(watch?: WatchStatus): NonNullable<AdminTiles["comc"]> {
  if (!watch) return { status: "Checking connection…", tone: "attention" };
  if (!watch.available) return { status: "Unavailable", tone: "inactive", detail: watch.message ?? undefined };
  if (watch.phase === "running") return { status: "Scanning", tone: "connected" };
  if (watch.phase === "needs_sign_in") return { status: "Sign in required", tone: "attention", detail: watch.message ?? undefined };
  if (watch.phase === "paused" && watch.message) return { status: "Watch paused", tone: "problem", detail: watch.message };
  if (watch.connected) return { status: "Connected", tone: "connected",
    detail: watch.enabled ? "Hourly watch on" : "Hourly watch off" };
  if (watch.enabled) return { status: "Hourly watch on", tone: "attention" };
  return { status: "Hourly watch off", tone: "attention" };
}

export function ConnectionDashboard({ session, connection, github, watch, onPage, openChatgpt, refresh }: {
  session: GoogleSession;
  connection?: ChatgptConnection | null;
  github?: GitHubStatus;
  watch?: WatchStatus;
  onPage: (page: AppPage) => void;
  openChatgpt: () => void;
  refresh: () => void;
}) {
  return <AdminHome refresh={refresh} tiles={{
    google: { status: "Signed in", tone: "connected", detail: session.profile?.email ?? undefined,
      open: () => onPage("Account") },
    chatgpt: { ...chatgptStatus(connection), open: openChatgpt },
    media: { status: "Available", tone: "connected", detail: "Shared media library",
      open: () => onPage("Media") },
    projects: { status: "Available", tone: "connected", detail: "Private project catalog",
      open: () => onPage("Projects") },
    github: { ...githubTileStatus(github), open: () => onPage("GitHub") },
    hockey: { status: "Available", tone: "connected", detail: "Saved COMC catalog data",
      open: () => onPage("Hockey Cards") },
    comc: { ...comcStatus(watch), open: watch?.available ? () => onPage("Hockey Cards") : undefined },
    "local-llm": { status: "Configured", tone: "attention", detail: "Availability is checked when you send a message.",
      open: () => onPage("Local LLM Chat") },
  }} />;
}
