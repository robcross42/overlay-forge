# Upper Deck native authentication

Status: **owner-reported successful manual validation on 2026-09-08 for current login, saved-login persistence and Delete PII workflows**. This is owner acceptance, not agent-observed authenticated traffic. The matching HAR was located beside the supplied Markdown brief and inspected locally for structure. No captured password, cookie, redirect token or account detail was replayed, printed or committed.

## Observed flow

The HAR and captured public store JavaScript establish:

1. `POST /auth/Auth/LoginForIdentity` sends multipart fields `email`, `password`, `rememberMe`, `twoFactorCode`, `site`, `platform`. Public JavaScript checks `success.Requires2FA`; the HAR omits this response body. The adapter fails closed if the contract differs.
2. A two-factor challenge repeats identity validation with the supplied code. The native adapter permits one code prompt and stops if the challenge remains.
3. `POST /auth/Auth/Login` sends form-urlencoded fields above plus `returnPath`. `site` and `returnPath` use `https://www.upperdeckepack.com/Store/`, `platform` is `ePack`, `rememberMe` is empty/false. The captured 302 points to `/Store/` with `token`, `rememberMe`, `destination` query fields; values are never logged.
4. `GET /Store/api/User/Load` returns JavaScript shaped `window['clientData'] = {...}`. Rust parses only that assignment as JSON, without executing JavaScript. It checks nonempty Email/Username, `userFullyLoaded`, no user error and matching email on initial login. React receives only an authenticated flag and verification timestamp. No private account response is persisted.

The HAR also shows HasValidToken and KeepAlive. Neither is needed for this explicit-login/verify implementation; no indefinite keepalive runs. The original authentication capture had no collection-navigation requests; the updated capture supplied for #29 includes ViewCards pages.

## Credentials and sessions

Upper Deck products → account session now has inline Email / username and masked Password fields (#22). The current endpoint requires the e-Pack email address. Sign in clears the password field and sends transient input to Rust; only a two-factor challenge opens the native Windows prompt. Canceling that prompt ends the attempt.

Store credentials encrypted in the database is unchecked for a new installation. Successful verified sign-in with it enabled stores current-user Windows DPAPI ciphertext. Sign in with saved credentials decrypts in Rust without populating the form or returning plaintext to React. Storage does not imply automatic login; shutdown still clears the session. Unchecking deletes saved credentials while retaining any current session.

Delete PII clears entered fields, deletes saved login data from the active database, and signs out. It preserves collection/catalog data; older backups may contain encrypted copies. Verify session rechecks User/Load; failure clears the session. Clear app session drops cookies while retaining explicitly saved credentials.

This explicitly authorized inline form supersedes the former native-only credential-entry boundary. No saved plaintext, cookie, token, private account response or OTP is returned to React or included in provider snapshots. No secret is logged. Owned Rust/DPAPI buffers are wiped where controlled; JavaScript and HTTP-library copies cannot be guaranteed wiped. See [security/storage review](../SECURITY.md).

Authentication has 10-second connect/30-second request timeouts, 2 MB parsed-response limits, no automatic login retries, and at most five same-origin HTTPS 301/302/303 redirects. Cross-origin, insecure, credential-bearing URL and method-preserving redirects are rejected. Errors omit bodies, account fields and redirect URLs. Fresh credentials are required for live validation; captured secrets are not reused.

## Validation and fallback

Synthetic tests cover script parsing, mismatch/expiration, two-factor sequencing, rejection without retries, status-only response IPC and origin restrictions. These do not prove live login success. The ignored `live_native_authentication_observation` test uses the Windows prompt and checks login plus a second User/Load request; it never runs in CI.

If interactive site checks or unsupported redirects prevent native login, the fallback design is a bounded native WebView with approved origins and backend-only session handoff, then native HTTPS. Secure fallback handoff remains unimplemented/unvalidated. Browser automation is not required for catalog/odds.

Authenticated collection ingestion now reuses this session; see [collection integration](UPPER_DECK_COLLECTION.md). Store products never become owned cards, and source template quantities remain separate from manually managed inventory positions.
