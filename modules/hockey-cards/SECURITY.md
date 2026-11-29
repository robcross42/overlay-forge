# Security and privacy

The alpha stores card identities, owned positions, source IDs, notes, observation references, estimates, ownership history and import/refresh records in local plaintext SQLite under `%APPDATA%\com.robcross42.hockeycardcompanion`. Backups contain the same private information. Windows account and disk access controls protect these files; inventory records are not encrypted. Optional e-Pack login credentials are stored separately as Windows current-user DPAPI ciphertext (#22).

The app transmits no collection data. Explicit e-Pack login sends entered email/password only through native HTTPS to e-Pack. The account form may transiently handle entered credentials; it never receives decrypted saved credentials, cookies or tokens. Opt-in saving occurs after verified login and uses Windows-managed user protection, not an embedded key. Two-factor codes and session cookies are not persisted. React has no filesystem or HTTP plugin capability, and the CSP restricts external connections. See [credential security](docs/SECURITY.md).

Delete PII in the account section deletes saved login data from the active DB and signs out; collection data and older backup copies are retained. Backup credentials may require the original Windows profile. Other processes under that profile can access DPAPI-protected data. Database backups remain private.

To remove local/provider data, close the app and remove its dedicated app-data directory and any separately copied backups only after preserving anything needed. Provider catalog evidence and encrypted saved login records are included in the database. Do not delete another application's data.

Report security concerns privately to the repository owner. Do not post credentials, session material or private collection exports in issues. Dependencies are locked; npm audit and Dependabot support maintenance. Unsigned alpha executables are not represented as signed or production-ready.
