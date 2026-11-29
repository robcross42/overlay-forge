# Provider capture handling

HAR files may contain password POST bodies, cookies, redirect tokens, authorization headers, account details and session identifiers. Keep captures outside this repository. HAR/compressed HAR/SAZ names are ignored, but ignore rules are not sanitization. Never force-add a capture or paste it into tickets, logs, model output or fixtures.

Derive minimal synthetic fixtures from verified structure. Remove credentials, tokens, cookies and personal data before committing any captured fixture. Catalog fixtures are synthetic. The matching authenticated HAR was inspected locally for request/response structure; credential values were neither replayed nor committed.

Public requests send genre, product IDs and application user agent to Upper Deck over HTTPS. No inventory or credentials are transmitted. The public jar is memory-only and discarded after sync. HTTP errors omit response bodies/headers. React has no HTTP capability; provider text is escaped. Inline account credentials are transient form input sent to Rust through a narrow login command (#22). Bounded public JSON is persisted locally for provenance.

The authenticated client accepts transient email/password input from the account form (explicit owner-authorized exception in #22), then sends it only to the existing same-origin e-Pack endpoints. The password field is cleared on submit. No browser storage or logging is used. Saved plaintext, cookies, tokens and private account responses are never returned to React. The frontend only receives authentication time/status and a saved-credentials flag. JavaScript/IPC/HTTP internal copies cannot be guaranteed wiped.

The opt-in save checkbox stores email and password together as Windows current-user DPAPI ciphertext in SQLite, only after successful account verification. DPAPI keys are managed by Windows, never embedded in the app/database. Application-specific entropy separates this blob format but is not a secret key. Other processes running as the same Windows user are inside this trust boundary. See [Microsoft DPAPI documentation](https://learn.microsoft.com/en-us/windows/win32/api/dpapi/nf-dpapi-cryptprotectdata).

Saved login decrypts only inside Rust. Owned buffers use zeroizing wrappers and DPAPI allocations are wiped/freed. Two-factor codes still use a native prompt and are never saved. Session cookies remain memory-only. Unchecking storage deletes the saved row. Delete PII clears account form fields, deletes the saved row with SQLite secure_delete enabled and drops the app session; collection/provider catalog records are retained. Deletion is serialized against login, does not erase prior backups, and is not forensic erasure of disk/swap. Failure is reported without falsely claiming deletion.

Schema v3 creates a ciphertext-only account_credentials table after a pre-v3 backup. Backups containing saved credentials should remain private and may require the original Windows profile to unlock. Recovery on another profile: forget the saved record and enter credentials again. See [authentication boundary](providers/UPPER_DECK_AUTH.md) and [recovery](DATA_MODEL.md).

## Collection and image boundary (#29)

The owner-authorized collection endpoint reuses the existing verified Session. Account scope is a SHA-256 hash of the normalized verified username; raw Owner profiles and authentication material are excluded from stored page evidence. Only observed card-level fields are retained, with bounded pages and atomic completion. Account mismatch or incomplete pagination fails closed. Collection data remains private in the app DB/backups; login-only Delete PII retains it as previously disclosed.

Images use a separate unauthenticated client restricted to HTTPS img.comc.com collection image paths, with redirects disabled, bounded bodies and allowed MIME/signatures. No session cookies or headers are sent to COMC. Image requests disclose the referenced image ID to that host. Optional offline BLOB caching uses source URL and validators; metadata synchronization is independent. The CSP still blocks direct remote frontend connections. See [collection contracts and limits](providers/UPPER_DECK_COLLECTION.md).
