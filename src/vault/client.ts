import { invoke } from "@tauri-apps/api/core";

export type ItemKind = "login" | "note" | "secret";
export interface ItemRef { kind: ItemKind; id: string }
export interface CredentialRef { item: ItemRef; field: string }
export interface VaultItem { item: ItemRef; title: string; fields: string[] }
export interface Catalog { items: VaultItem[]; matches: number }
export interface VaultStatus { state: "ready" | "locked" | "signedOut"; message: string }

export class VaultClient {
  constructor(private readonly sessionId: string) {}
  private query<T>(input: object): Promise<T> {
    return invoke<T>("vault_query", { sessionId: this.sessionId, input });
  }
  status() { return this.query<VaultStatus>({ action: "status" }); }
  catalog(kind: ItemKind, search: string) { return this.query<Catalog>({ action: "catalog", kind, search }); }
  reveal(reference: CredentialRef) { return this.query<{ value: string }>({ action: "reveal", reference }); }
  sync() { return this.query<void>({ action: "sync" }); }
  lock() { return this.query<void>({ action: "lock" }); }
  binding() { return this.query<CredentialRef | null>({ action: "binding", consumer: "gitHub" }); }
  bind(reference: CredentialRef | null) {
    return this.query<void>({ action: "saveBinding", consumer: "gitHub", reference });
  }
  backup() { return invoke<boolean>("vault_backup", { sessionId: this.sessionId }); }
  installationGuide() {
    return invoke<void>("projects_open_web_link", { sessionId: this.sessionId, target: "https://cli.dashlane.com/install" });
  }
}
