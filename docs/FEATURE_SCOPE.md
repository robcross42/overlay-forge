# Overlay Forge Host Scope

Projects is an administrator-only desktop catalog inside the main shell. It supports add/edit,
search, stage filters, Waiting on me, archive/restore and named permanent deletion from Archived.
Entries point to existing repos/documents/workspaces; they never own or alter linked content.
Projects is an approved exception to the older restriction on embedding additional product UI:
it is host-owned tracking, not a migration of another product. Projects has no browser route.

In scope: private product discovery, explicit typed target dispatch, retained last-used product state, host window state, resident lifecycle, and the approved personal AI anchor described in [AI Anchor Decision and Delivery](AI_ANCHOR.md). Google authentication belongs to the main host and returns to its dashboard; it does not auto-launch a module.

The AI anchor includes Google primary identity, separately authorized service access, extensible connected accounts, ChatGPT/Codex shared AI connections, monitoring, action approvals, and Dot feasibility. The resident shell, local request-state demonstration, native ChatGPT sign-in, fixed streaming account verification and multi-turn ChatGPT composer with protected local history are implemented. Account read/write, scheduled remote monitoring, hosted services and module connection APIs remain unavailable.

Google desktop identity and family/admin roles are implemented. The administrator is pinned to the first verified Google issuer/subject matching the locally configured admin Gmail. ChatGPT is administrator-only; family sessions have integrated Media and product-navigation access. Family-facing curated prompts/responses, including similar-media discovery, are future work and do not authorize ordinary family chat. See [Google setup and boundaries](../README.md#google-sign-in-and-family-access). Host roles do not change standalone product authentication or data ownership.

Integrated Media UI and native execution are in scope under the 24 November direction; product-domain code remains in Media. Out of scope: embedding other products, product settings/data migration, dynamic code loading, marketplace behavior, automatic updates, and executable commands stored in SQLite or editable configuration. Hosted monitoring requires separate authorization.

The main and compact views report the last verified ChatGPT stream event alongside a five-second local status check. See [verified progress status](AI_ANCHOR.md#top-priority-scheduled-verified-progress-status) for freshness and remote reconciliation limits.

Product work belongs in the Media, Gaming, Retirement, or Journal repository and maintains that product's own version. Host integration pins the chosen Media version. Journal adds only a fixed local browser target to the host; its responsive UI, server, SQLite storage, and OpenAI integration remain independently owned. Hosting and sign-in are deferred.

Deferred module concepts are not current scope. `LanInputBridge` is recorded in
[Future Module Concepts](FUTURE_FEATURES.md); implementing it requires an explicit decision to
change the current host-only repository boundary.

## Windows Dashlane workspace

The Windows desktop administrator can open **Dashlane** to search read-only logins, secure notes
and secrets, explicitly reveal/copy one field, synchronize, lock the CLI, bind a GitHub API token,
and save an encrypted CLI backup (#97). Family sessions, compact prompts and browser clients have
no vault command access. Ubuntu and standalone products receive no new credential access.

### Setup and account requirements

Install Dashlane's signed Windows x64 executable as
`%LOCALAPPDATA%\OverlayForge\tools\dashlane\dcli.exe`. The host uses only that fixed user-owned
path, not the current directory, PATH, a renderer-supplied executable or shell commands.
The upstream signed `6.2642.0` executable passed SHA-256 and Authenticode verification and starts
on this machine. Signed `6.2649.1` passes those integrity checks but fails even `--version` because
its bundled `playwright-core/browsers.json` is missing. Recheck newer upstream releases before
upgrading; no vendor executable is committed to this repository.

In PowerShell, from any directory, register or unlock interactively:

```powershell
& "$env:LOCALAPPDATA\OverlayForge\tools\dashlane\dcli.exe" sync
```

Complete Dashlane's own email/master-password/second-factor prompts, then choose **Refresh status**
in the workspace. Passwordless accounts are unsupported by the CLI. Unattended reads require
Dashlane's OS-protected saved-master-password setting (the CLI default); disabling it leaves the
CLI locked to Overlay Forge. The host does not collect or store the master password or change
that setting. SSO has its own Chrome/keychain requirements. [Dashlane authentication](https://cli.dashlane.com/personal/authentication).

### Vault and credential boundaries

The CLI remains responsible for account selection, device registration, encrypted local cache,
OS-protected key material and synchronization. Reads may trigger its normal automatic sync.
CLI JSON listing returns full records to native memory; the host strips values before returning
item titles, IDs and available field names. Only an explicit reveal sends one selected value to
React. Native output buffers and parsed values are cleared on drop where practical; this does
not promise elimination of all OS, WebView or allocator copies.

Revealed UI values hide after 60 seconds, on window blur, navigation and session unmount.
Late reveal responses after blur/unmount are discarded. Copying is explicit; system clipboard
history may retain the value. Lock runs the CLI lock command and verifies locked status.
Signing out of Overlay Forge removes private UI access but does not lock or log out the external
CLI. Programs running as the same Windows user remain outside this application-role boundary.

`VaultService` is the shared native resolver. Its closed consumer registry currently contains
GitHub only. The administrator binds an exact item UUID, type and allowed field; saving verifies
that reference. SQLite stores only the reference. Each GitHub request resolves the token in
native memory and sends it only to the existing GitHub API client. It is not injected into AI
context or renderer DTOs. A bound-reference failure reports an actionable error without silently
using another credential. **Use direct GitHub credential** removes the binding and restores the
existing `OVERLAY_FORGE_GITHUB_TOKEN` setup. ChatGPT retains its plan-based authentication.

Future modules must explicitly join the consumer registry and use the resolver in their backend;
the vault is not automatically distributed. Standalone-product IPC, Ubuntu/browser access and
cross-machine credential forwarding are deferred. [Dashlane vault interface](https://cli.dashlane.com/personal/vault).

### Encrypted CLI backup

**Save encrypted CLI backup** uses a native destination picker, runs `dcli backup` in a unique
private app-data staging directory, checks the SQLite format header and copies the result to a
new file. Existing destination files are never overwritten. Normal success/failure removes
staging; a process crash or failed cleanup can leave a `dashlane-backup-<UUID>` directory in the
private host app-data directory. Retain or remove those encrypted remnants deliberately.

This is Dashlane's CLI SQLite copy, with encrypted vault transactions plus sensitive account/device
metadata and device secrets. It is not whole-file opaque encryption, a `.dash` export, or an
Overlay Forge-defined encryption format. Store it privately. Recovery has not been validated;
attachment/passkey recovery is not promised. Use Dashlane's application for official `.dash`
export/import and maintain a separate recovery method. [CLI backup format](https://cli.dashlane.com/personal/backup).

Payment/bank-account viewing, personal-ID browsing, attachments, passkey operations, vault writes
and native `.dash` export/import are not implemented. The CLI currently exposes no payment or
vault-writing commands; those require an upstream supported capability or separate review.

### Validation status

Frontend/native development builds, version consistency and scoped diff review passed for
1.12.1. The host catalog adapter now compiles its automatic indexing runner/error mapper only
on Linux; other platforms retain administrator authorization and return an explicit Ubuntu-only
message. The existing Linux runner and all `modules/hockey-cards` source remain unchanged.
No Ubuntu service or checkout was modified. Linux execution was not revalidated on Windows.

Agent-observed Windows launch: the development executable runs from the isolated Dashlane
worktree, and its main WebView loads the matching frontend at `http://localhost:1420/`.
The app is waiting for owner Google sign-in in the system browser. The signed installed CLI
reports `6.2642.0` and `Logged in: No`; no vault authentication or contents were accessed.
Authenticated reads, native picker/export, bindings, family/stale-session rejection and backup
recovery still need owner runtime acceptance. Tests not run (rapid-development policy).

## Approved browser clients

The 24 November direction authorizes a headless Ubuntu server behind HTTPS, Google Web OAuth and a locally managed email allowlist. Browser clients access the shared family Media library without a desktop installation. Local LLM Chat is available to the configured browser owner, with in-memory conversations sent to Ubuntu’s loopback Ollama runner. Desktop administration and native ChatGPT remain private. Hosted infrastructure provisioning, public DNS/TLS setup and Google Web OAuth client creation remain owner configuration, described in [Browser server setup](BROWSER_SERVER.md).
