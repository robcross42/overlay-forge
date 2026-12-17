# Overlay Forge Host Scope

The owner-approved [sidebar and Hockey Card Companion UI plan](HOCKEY_CARDS_UI_PLAN.md)
records the next navigation and workspace reorganization. It is a pending implementation
specification, not a description of current runtime behavior.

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

## Planned Dashlane connectivity

Overlay Forge plans to let the desktop administrator opt in to retrieving an API key from a
specific Dashlane vault item. Start with the Windows desktop workflow and keep the directly
configured API key available. See [feature #97](https://github.com/robcross42/overlay-forge/issues/97).

Confirm the account and platform requirements before implementation. Dashlane documents vault
secret reads through its CLI and describes its public API as read-only access to team account data.
[Dashlane developer resources](https://www.dashlane.com/developers) and
[Dashlane vault secret reads](https://cli.dashlane.com/personal/secrets/read) describe the supported interfaces.

The native backend would resolve the configured item by reference and keep secret values out of
the React frontend, SQLite, and logs. Missing items, expired authorization, and unavailable
connectivity should produce an actionable status and leave direct API-key setup available.

## Approved browser clients

The 24 November direction authorizes a headless Ubuntu server behind HTTPS, Google Web OAuth and a locally managed email allowlist. Browser clients access the shared family Media library without a desktop installation. Local LLM Chat is available to the configured browser owner, with in-memory conversations sent to Ubuntu’s loopback Ollama runner. Desktop administration and native ChatGPT remain private. Hosted infrastructure provisioning, public DNS/TLS setup and Google Web OAuth client creation remain owner configuration, described in [Browser server setup](BROWSER_SERVER.md).
