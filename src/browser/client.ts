import type { Command as BoardCommand, Snapshot } from "../endeavours/model";
import { browserHockeyCommands, type HockeyCommand, type HockeyTransport } from "../app/hockeyTransport";
import type { GitHubDetails, GitHubRepositoriesPage, GitHubStatus } from "../app/GitHubRepositories";
import type { Project, ProjectsTransport } from "../projects/client";
import type { ComcWatchDigest } from "../../modules/hockey-cards/src/ComcWatchNotice";
import type { ResearchTransport } from "../../modules/hockey-cards/src/ComcResearchScanner";
import type { MarketTransport } from "../../modules/hockey-cards/src/ComcMarket";
import type { SalesCaptureTransport, SalesTransport } from "../../modules/hockey-cards/src/ComcSalesHistory";
import type { InventoryCaptureTransport, InventoryTransport } from "../../modules/hockey-cards/src/ComcInventory";
import type { MediaTransport } from "../../modules/media/src/embedded";

export interface BrowserSession {
  email: string;
  name: string | null;
  csrfToken: string;
  navigationCollapsed: boolean;
  administrator: boolean;
  canPreviewFamily: boolean;
  familyPreview: boolean;
  chatgptEnabled: boolean;
  projectsEnabled: boolean;
  endeavoursEnabled: boolean;
  localLlmEnabled: boolean;
  hockeyInventoryEnabled: boolean;
  hockeyInventoryCanImport: boolean;
  hockeySalesEnabled: boolean;
  hockeyMarketEnabled: boolean;
  hockeyWatchEnabled: boolean;
}

export interface ChatgptStatus {
  state: string;
  detail: string;
  observedAt: number | null;
  account: string | null;
  models: { slug: string; displayName: string }[];
}

export interface LocalChatMessage {
  role: "user" | "assistant";
  content: string;
}

/** Same-origin cookies authenticate browser clients; tokens never enter browser storage. */
export class BrowserClient {
  constructor(private readonly expired: () => void) {}

  async session(): Promise<BrowserSession | null> {
    const response = await fetch("/api/session", { credentials: "same-origin", cache: "no-store" });
    if (response.status === 401) return null;
    if (!response.ok) throw new Error("Browser server unavailable. Open the server URL rather than the desktop preview.");
    return response.json() as Promise<BrowserSession>;
  }
  private async post<T>(path: string, csrf?: string, body: unknown = {}): Promise<T> {
    const response = await fetch(path, {
      method: "POST", credentials: "same-origin", cache: "no-store",
      headers: { "Content-Type": "application/json", ...(csrf ? { "X-OF-CSRF": csrf } : {}) },
      body: JSON.stringify(body),
    });
    if (response.status === 401) { this.expired(); throw new Error("Your session ended. Sign in again."); }
    if (!response.ok) {
      const data: unknown = await response.json().catch(() => null);
      const detail = data && typeof data === "object" && "error" in data && typeof data.error === "string" ? data.error : "The request could not be completed.";
      throw new Error(detail);
    }
    return response.status === 204 ? undefined as T : response.json() as Promise<T>;
  }
  async signIn(): Promise<void> {
    const { url } = await this.post<{ url: string }>("/auth/start");
    const destination = new URL(url);
    if (destination.protocol !== "https:" || destination.hostname !== "accounts.google.com") throw new Error("Invalid sign-in destination.");
    window.location.assign(destination.href);
  }
  logout(csrf: string): Promise<void> { return this.post("/auth/logout", csrf); }
  setFamilyPreview(csrf: string, enabled: boolean): Promise<BrowserSession> {
    return this.post("/api/session/family-preview", csrf, { enabled });
  }
  saveNavigation(csrf: string, collapsed: boolean): Promise<void> { return this.post("/api/navigation", csrf, { collapsed }); }

  githubStatus(csrf: string): Promise<GitHubStatus> {
    return this.post("/api/github", csrf, { action: "status" });
  }

  githubRepositories(csrf: string, page: number): Promise<GitHubRepositoriesPage> {
    return this.post("/api/github", csrf, { action: "repositories", page });
  }

  githubDetails(csrf: string, repository: string): Promise<GitHubDetails> {
    return this.post("/api/github", csrf, { action: "details", repository });
  }

  chatgptStatus(csrf: string): Promise<ChatgptStatus> {
    return this.post("/api/chatgpt/status", csrf);
  }
  async chatgptSignIn(csrf: string): Promise<void> {
    const { url } = await this.post<{ url: string }>("/api/chatgpt/start", csrf);
    const destination = new URL(url);
    if (destination.origin !== "https://auth.openai.com" || destination.pathname !== "/api/accounts/authorize") {
      throw new Error("Invalid ChatGPT sign-in destination.");
    }
    window.location.assign(destination.href);
  }
  chatgptCancelSignIn(csrf: string): Promise<void> { return this.post("/api/chatgpt/cancel-sign-in", csrf); }
  chatgptDisconnect(csrf: string): Promise<void> { return this.post("/api/chatgpt/disconnect", csrf); }
  chatgptStop(csrf: string): Promise<void> { return this.post("/api/chatgpt/stop", csrf); }
  chatgptReply(csrf: string, model: string, messages: LocalChatMessage[]): Promise<{ content: string }> {
    return this.post("/api/chatgpt/chat", csrf, { model, messages });
  }
  localChat(csrf: string, messages: LocalChatMessage[]): Promise<{ content: string }> {
    return this.post("/api/local-llm/chat", csrf, { messages });
  }

  endeavours(csrf: string, command: BoardCommand): Promise<Snapshot> {
    return this.post<Snapshot>("/api/endeavours", csrf, command);
  }

  projectsTransport(csrf: string): ProjectsTransport {
    const command = <T>(action: string, args = {}) => this.post<T>("/api/projects", csrf, { action, ...args });
    return {
      list: query => command<Project[]>("list", { query }),
      save: (id, draft) => command<string>("save", { id, draft }),
      archive: (id, archived) => command<void>("archive", { id, archived }),
      delete: (id, confirmation) => command<void>("delete", { id, confirmation }),
      openWebLink: async target => {
        const url = new URL(target);
        if (url.protocol !== "https:" || url.username || url.password) throw new Error("Invalid HTTPS link.");
        window.open(url.href, "_blank", "noopener,noreferrer");
      },
      github: {
        link: (id, repository) => command<void>("link", { id, repository }),
        unlink: id => command<void>("unlink", { id }),
        refresh: id => command<void>("refresh", { id }),
      },
    };
  }

  hockeyDesktopTransport(csrf: string): HockeyTransport {
    const allowed: ReadonlySet<HockeyCommand> = new Set<HockeyCommand>(browserHockeyCommands);
    return {
      command: <T>(command: HockeyCommand, args = {}) => {
        if (!allowed.has(command)) return Promise.reject(new Error("This command requires the Ubuntu desktop."));
        const path = command === "hockey_physical" ? "/api/hockey/physical" : "/api/hockey/desktop";
        return this.post<T>(path, csrf, { command, args });
      },
    };
  }

  hockeyResearchTransport(csrf: string): ResearchTransport {
    return {
      start: (query) => this.post("/api/hockey/research/start", csrf, query),
      poll: (id, cancel) => this.post("/api/hockey/research/poll", csrf, { id, cancel }),
    };
  }

  hockeyMarketTransport(csrf: string): MarketTransport {
    return (sort, hideAt, hideAuctions, minAsking) => this.post("/api/hockey/market", csrf, { sort, hideAt, hideAuctions, minAsking });
  }

  comcWatchDigest(csrf: string): Promise<ComcWatchDigest> {
    return this.post("/api/hockey/watch/digest", csrf);
  }

  acknowledgeComcWatch(csrf: string, ids: number[]): Promise<void> {
    return this.post("/api/hockey/watch/ack", csrf, { ids });
  }

  hockeySalesTransport(csrf: string): SalesTransport {
    return (card, allConditions) => this.post("/api/hockey/sales", csrf, { card, allConditions });
  }

  hockeyInventoryCapture(csrf: string): InventoryCaptureTransport {
    return (capture) => this.post("/api/hockey/inventory/import", csrf, capture);
  }

  hockeySalesCapture(csrf: string): SalesCaptureTransport {
    return (observation) => this.post("/api/hockey/sales/observe", csrf, observation);
  }

  hockeyInventoryTransport(csrf: string): InventoryTransport {
    return (query) => this.post("/api/hockey/inventory", csrf, query);
  }

  mediaTransport(csrf: string): MediaTransport {
    return async <T>(command: string, args = {}): Promise<T> => {
      const opensLink = ["open_media_streaming_target", "open_book_link", "open_book_data_source"].includes(command);
      const popup = opensLink ? window.open("about:blank", "_blank") : null;
      if (opensLink && !popup) throw new Error("Allow a new tab to open this link.");
      if (popup) popup.opener = null;
      try {
        const value = await this.post<T>(`/api/media/${encodeURIComponent(command)}`, csrf, args);
        if (popup) {
          if (typeof value !== "string") throw new Error("The link is unavailable.");
          const url = new URL(value);
          if (!["http:", "https:"].includes(url.protocol)) throw new Error("The link is not a web address.");
          popup.location.replace(url.href);
          return undefined as T;
        }
        return value;
      } catch (cause) { popup?.close(); throw cause; }
    };
  }
}
