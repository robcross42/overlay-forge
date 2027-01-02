# Browser server

The headless Rust server serves Media and owner-authorized product services to Edge, Brave and other normal browsers. Saved data remains available without a display session. The administrator can also control COMC sync jobs through the running Ubuntu desktop application. Browser users get the family Media library and Account controls, and the configured owner gets the administrator navigation and enabled products. Browser endpoints expose explicitly authorized product operations. All approved accounts share this server's Media library; it is not partitioned by Google account.

## Configure Google and HTTPS

Choose an HTTPS hostname, such as `https://app.example.com`. In Google Auth Platform create an OAuth client with application type **Web application**, rather than reusing the Desktop OAuth client. Register the exact authorized redirect URI `https://app.example.com/auth/callback`. Download its Web client JSON and store it outside the repository at `/etc/overlay-forge/google-web-client.json`, readable only by the server's OS user (`chmod 600` on Ubuntu). Do not paste its secret into chat, frontend environment variables or Git. The server reads the JSON and uses fixed Google endpoints; it never sends the client secret to the renderer. See [Google's Web server OAuth setup](https://developers.google.com/identity/protocols/oauth2/web-server).

Configure the Google consent audience/test-user list as required by your Google project's publishing state. Google's consent audience and this app's manual allowlist are independent gates: completing Google sign-in alone does not grant access.

Copy [server.example.json](../deploy/server.example.json) to `/etc/overlay-forge/server.json`, change `public_origin`, and set the paths for your installation. Relative paths resolve from the config file's directory. The server creates a private data directory on Ubuntu; an existing one must have mode `700` and belong to the service user. Keep Google JSON and data directories outside the frontend directory; startup rejects these private paths inside the public static directory. `frontend_dir` must point only to the built `dist` folder.

`media_database` is optional. By default Media uses `/var/lib/overlay-forge/overlay-forge-media.sqlite3`. To reuse an existing Ubuntu library, point it at that machine's existing product database (typically `$HOME/.local/share/com.overlayforge.media/overlay-forge-media.sqlite3`) and give the service user access to that directory. Nothing copies credentials, databases or private data from Windows. Do not point Media at the desktop host database. Metadata provider credentials use the same backend environment variables documented in the Media repository.

The server binds only to loopback (`127.0.0.1:4280` by default). Terminate public TLS with your existing reverse proxy and preserve the original Host header. Configure the app's exact public HTTPS origin; the app ignores forwarded-host/protocol headers and rejects another Host or cross-origin API writes. Do not expose the loopback port as a public plaintext service. [nginx.example.conf](../deploy/nginx.example.conf) shows TLS proxying and per-client login request limiting; supply your own domain/certificates before enabling it. The bounded OAuth-attempt pool is not a substitute for edge rate limiting. If another proxy sits in front of Nginx, configure its trusted real-IP handling there so rate limiting uses client addresses. See [Nginx rate limiting](https://nginx.org/en/docs/http/ngx_http_limit_req_module.html).

### Host the family site at your public IP

Use a name such as `crosstalk.example.com` on a domain you control. Point its DNS record to your public IP. If your ISP rotates the address, keep the record current with dynamic DNS. Confirm that your router has a publicly reachable address and can forward TCP 443 to the Ubuntu server before using direct hosting. Google requires a hostname for public OAuth callbacks, including when the hostname points to your home IP. See [Google's redirect URI rules](https://developers.google.com/identity/protocols/oauth2/web-server#uri-validation).

Configure a TLS reverse proxy and an automatically renewed certificate for the hostname. Forward HTTPS to the proxy and have it pass the original Host header to the loopback Overlay Forge server. Use port 80 for HTTP-to-HTTPS redirection and HTTP-01 certificate validation if applicable. DNS-01 validation can issue the certificate without opening port 80. See [Let's Encrypt challenge types](https://letsencrypt.org/docs/challenge-types/).

Set `public_origin` to the exact HTTPS origin and register that origin's `/auth/callback` in your Google Web OAuth client. A separate HTTPS service and private configuration let the local development listener continue using its own origin. Browser ChatGPT requires the HTTP loopback origin. Configure the family site's Media database and the owner modules you want to serve. Approve only the owner and intended family email addresses using the HTTPS service's configuration. Test the hostname off your home network with the owner, an approved family account and an unapproved account before sharing the link.

## Run on Ubuntu

From the host repository root, with a Rust toolchain, C build tools and Node/npm installed:

```sh
git submodule update --init --recursive -- modules/media
npm ci
npm run build
cargo run --manifest-path server/Cargo.toml -- --config /etc/overlay-forge/server.json serve
```

This is development execution, not an installer or packaged release. Leave this process running, or use your existing process supervisor under an unprivileged OS account with access only to the configuration and data it needs. Public TLS, DNS, firewall and service installation are owner-managed; no deployment is performed by this change.

## Metadata search credentials

Google sign-in does not configure metadata providers. Movie/TV search and import require `TMDB_API_READ_ACCESS_TOKEN` in the **running server process** environment. Books uses `GOOGLE_BOOKS_API_KEY` for Google Books, with Open Library fallback and optional Hardcover configuration documented in the Media repository. A missing token is a server setup issue regardless of the client browser; saved local titles and manual entry remain available.

For the current Ubuntu user service, store provider variables in a private file such as `~/.config/overlay-forge/providers.env` (directory mode 700, file mode 600), outside Git. Enter credentials locally; do not put them in frontend variables, chat or command arguments. Then run `systemctl --user edit overlay-forge-browser.service` and add this service override, replacing the home path if needed:

```ini
[Service]
EnvironmentFile=/home/robolinux/.config/overlay-forge/providers.env
```

After the file exists, run `systemctl --user daemon-reload` and `systemctl --user restart overlay-forge-browser.service`. A shell export alone does not update an already running systemd service, and Rust does not automatically load repository .env files. Missing-credential responses now tell signed-in browser users that server search is not configured without exposing provider details or secrets.

## Approve or revoke an email

Run these locally on the Ubuntu server using the same configuration and OS permissions. The server can remain running:

```sh
cargo run --manifest-path server/Cargo.toml -- --config /etc/overlay-forge/server.json approve parent@gmail.com
cargo run --manifest-path server/Cargo.toml -- --config /etc/overlay-forge/server.json list-access
cargo run --manifest-path server/Cargo.toml -- --config /etc/overlay-forge/server.json revoke parent@gmail.com
```

Approval requires a Google-authoritative Gmail or Google Workspace address. Third-party email addresses merely attached to a Google account are rejected even if Google's `email_verified` flag is true; Google is not authoritative for their ongoing mailbox ownership. See [Google's ID-token verification guidance](https://developers.google.com/identity/gsi/web/guides/verify-google-id-token). The first approved login pins the immutable Google subject. Revoking deletes all sessions for that email and every data request rechecks approval. Reapproving preserves the pinned account; it does not silently transfer access to a replacement Google identity.

Parents browse to your configured HTTPS URL, choose **Continue with Google**, and use their approved account. No desktop application installation is needed on their devices. Media links open on the requesting browser, never as programs on the server.

## Local Windows or Ubuntu browser development

Use the same server and frontend build. Put a local config outside Git with `public_origin` set to `http://localhost:4280`, `allow_http_localhost` set to `true`, writable local `data_dir`, your local `dist` path, and a Google Web client JSON registering the exact `http://localhost:4280/auth/callback` URI. Set `bind` to `127.0.0.1:4280`. Run the same command with that config path and browse to `http://localhost:4280`. On Windows use a full PowerShell path for the config; use `npm.cmd` for npm commands.

HTTP cookies without Secure are supported only in this explicit localhost mode; production requires HTTPS. `localhost` and `127.0.0.1` are different origins: browse using the configured host. `http://localhost:1420` is the desktop Vite preview, not the browser server.

## Admin Home and User view

The configured, verified administrator opens Admin Home by default in either the desktop app or the browser app. Both entry points use the same integration tiles and **Preview family access** button in the browser. The preview uses the signed-in owner’s session with family permissions for Media and Account plus a read-only preview of Endeavours as seen by a board member. The server blocks administrator endpoints for that session while preview is active, including after a reload. **Return to Admin view** restores normal permissions for the owner. The browser stores the choice with the session and clears it on sign-out or expiry.

The native app uses its own verified Google identity and ChatGPT connection. On Ubuntu it can use the GitHub token from the same private `~/.config/overlay-forge/providers.env` used by the browser service, or the existing `OVERLAY_FORGE_GITHUB_TOKEN` environment setting. Local LLM Chat uses the same loopback Ollama endpoint and model.

## Endeavours

Open **Endeavours** (the **END** button in the administrator rail) in the browser. Create an endeavour, then pick it to capture tasks by title. **Add with details** also supports milestones, planned dates, optional deadlines, next steps and private notes. Dates and times use Toronto local time. The calendar shows planned dates and deadlines. The upcoming list stays relative to today as you browse months. **History** includes completed and canceled entries. Use **Manage** to rename or archive a workspace. Archiving hides its records until restored.

The browser owner controls **Family access**. First approve each Google account for the server, then grant it board access here. A grant applies to **all** shared endeavours. New endeavours and owner entries start private. Enable sharing on the endeavour and check sharing on each item you want members to see. Members can read those items, add shared events and notices, and participate in the shared discussion. Everyone with access to that endeavour sees the entire discussion. Re-enabling sharing restores access to previous shared records. Contact links must use HTTPS. **Preview family access** is read-only. Removing a board grant leaves the server account intact. Revoking the server account removes its board grant.

The owner sees one in-app reminder panel across browser modules for scheduled items that have come up and deadlines due today or earlier. Wording rotates hourly. Recent input in a focused, visible Overlay Forge tab enables the panel. Losing focus or 15 minutes without interaction pauses it. Returning shows current items once, with no missed-message queue. **Snooze 1h** affects one reminder and leaves the task visible. Edit to reschedule, cancel, or change status. **Done** records completion. An expired browser session requires sign-in again.

This first version uses no system-wide input tracking, background push, Dot or ChatGPT integration. No reminders are delivered when the site is closed. The native desktop and the private Projects catalog do not provide board access. Each browser service uses its own configured data directory.

## Hockey Cards

The browser administrator uses the same Hockey Cards section layout, saved search profiles, scan results, ownership counts and full saved-sales charts as the native app. **Scan** starts, stops, resumes and monitors the same Ubuntu desktop worker, using its existing durable checkpoints. **Browse** displays the saved scan results even when the desktop app is unavailable. In **Scan → Scan collections**, choose **New collection**, give it a name, and select one or more saved searches. Select the collection to run its searches together when the current sync has finished. For example, a Young Guns collection can include every available 2020s Series 1, Series 2, and Extended Series profile. Use **View results** beside any collection to see the combined saved listings across its member searches, ranked and paginated as one list with ownership, recent sales and price histories. Editing membership affects subsequent runs and the collection’s displayed saved results.

In **Hockey Cards → Physical Inventory**, upload a screenshot and confirm the exact catalogue variant before saving the copy. On Ubuntu, screenshot recognition uses local Tesseract OCR (install the `tesseract-ocr` package on the host running the app or browser service). Catalogue search is available for manual matching, including parallels that are distinguishable only by artwork or foil. Screenshots stay in the private Hockey Cards database.

Click **Scan COMC Prices** in Physical Inventory to check the newest Recent Sales page for each distinct saved physical variant using the signed-in Ubuntu desktop. The section shows the observed raw USD sale range and date, when available. Regular COMC scans use their existing inventory and catalogue selection. Physical copies never add cards to those selections.

For the deployed port 3000 service, keep the Windows SSH tunnel open and browse to [http://127.0.0.1:3000/](http://127.0.0.1:3000/). Sign in with the approved owner account in **Admin view**. The server's `hockey_sales_database` points to the same private sales database as the desktop. Configure `hockey_inventory_database` with the desktop's completed inventory snapshot so the browser opens it read-only. Use a regular desktop sync to refresh the inventory. The browser **Settings** connection controls request sign-in on Ubuntu using its stored COMC credentials; any manual verification is completed in the app-owned Ubuntu window. If a disconnected sign-in stalls or fails, retry or use **Reset COMC session on Ubuntu** to clear the private COMC browser session and sign in again using the saved password.

The Ubuntu desktop must remain running with its verified administrator session for live sync controls. The browser server authorizes the Google owner and CSRF-protects every command; a same-user private Unix socket carries the typed sync requests to that desktop process. The desktop checks that the browser owner matches its active administrator. COMC credentials and provider requests remain owned by the desktop, and a missing desktop connection is shown as unavailable in the browser.

### Legacy browser capture setup

The following Brave extension instructions apply to earlier browser deployments with the capture and research workspace. The current administrator workspace uses the shared desktop sync worker and its saved data.

1. Open [Overlay Forge in Brave](http://127.0.0.1:3000/), sign in with the approved owner account, and open **Hockey Cards** in **Admin view**. If the page is unavailable, check the existing Ubuntu user service:

   ```sh
   systemctl --user status overlay-forge-browser.service
   curl -fsS http://127.0.0.1:3000/health
   ```

   Start the existing service with `systemctl --user start overlay-forge-browser.service` if it is stopped. Keep its active configuration and data paths together.

2. In `brave://extensions`, check that **Overlay Forge COMC Read-only Probe** is enabled. Use **0.5.2** or later so the market capture can skip eBay auction promotion tiles within the COMC result grid. If its unpacked files changed, enable **Developer mode**, click the circular reload icon on its card, and refresh Overlay Forge. Use your normal COMC sign-in in Brave. Local access for the extension is granted through Brave.
3. In **Market**, set the copy threshold, auction filter, and minimum price, then click **Refresh Market**. A COMC tab opens and closes after Overlay Forge saves the first Recently Added page. The **Captured** time advances and the active filters apply to the new rows. If COMC asks you to sign in, complete sign-in, return to Overlay Forge, and retry. The last saved results stay available after a failed refresh.
4. In **Inventory**, the last saved snapshot loads automatically. To read a fresh inventory snapshot, open COMC Inventory Manager, then click **Read COMC inventory** and **Save to Overlay Forge** in the extension. Refresh the Inventory pane after the save.
5. In **Sales History**, open a COMC card in Brave with Overlay Forge still open. Use **Read Recent Sales from this tab** if the card was already open. The popup reports the sales and pages scanned and how many rows were added. Replaying the same pages should report that all sales are already saved. The card’s catalog ID is the lookup key.

The active server configuration identifies the private data to keep when resuming: `data_dir/comc-browser-inventory.sqlite3` for imported inventory, `hockey_sales_database` for sales history, `hockey_market_snapshot` for the initial market snapshot, and `data_dir/comc-market-recently-added.json` for the latest successful refresh. Keep those files and the browser extension's unpacked folder outside source control.

The Hockey Cards source is part of the Overlay Forge checkout under [`modules/hockey-cards`](../modules/hockey-cards/README.md).

### Legacy browser research scanner

In the Ubuntu browser dev build, sign in as the configured Hockey Cards owner and choose **Hockey Cards → Research Scanner**. Select **Fixture** and click **Scan Recently Added**. The starting filters are RC only, serial numbered, up to 99 copies for sale, and one fixture lookup. The 12-copy RC has a USD completed sale, the 250-copy RC is excluded, and the card missing its copy count is flagged. The print run is shown separately. Switch to **RC or RY** to include the RY-only example. Repeat the same first scan to see the cached sale with zero new lookups.

**Saved Recently Added page** uses the configured `hockey_market_snapshot` and latest successful Market capture. It displays the capture timestamp. The scanner reuses a browser sales observation when its original source URL matches and the saved rows verify against the capture fingerprint. It shows up to 20 recent rows. History aggregated by catalog ID stays available in **Sales History**. A listing grade alone does not establish a transaction grade.

Filters are combined with AND. A card missing a strict filter field is flagged if it meets the other criteria, and receives no lookup. Saved pages support displayed copies, fixed USD asking price, season and condition when identifiable, and player/set labels when the visible text corroborates the URL. An explicit `/99` marker in the title establishes a print run. The existing capture lacks reliable RC/RY badge fields, so set **Rookie status** to **Any** to scan those saved rows. Without a print-run marker or structured serial status, use **Any** for serial numbering. The fixture provides structured fields to exercise both strict filters. **Cancel scan** stops before the next observation and keeps results already collected.

Live scanning is blocked. No COMC-supported endpoint or credential for automated research across both Recently Added listings and completed sales was verified. The public page access check returned HTTP 403. This scanner makes zero provider requests. A future automated live sales check requires an authorized read path and one specifically approved initial sales lookup. If it uses Brave, sign in on COMC directly in your primary profile. Stop on expired auth, a challenge, or access denial, and keep the browser session in Brave.

The private fixture cache at `data_dir/comc-research-fixture.sqlite3` expires after 24 hours and reuses successful empty responses. The scanner opens the existing sales database read-only. **No sales returned**, **Not fetched**, and **Lookup failed** are distinct.

### Use COMC in the Ubuntu desktop app

Open **Hockey Cards** to check a disconnected COMC session. When saved credentials are available, Overlay Forge checks the existing session and automatically fills and submits the COMC sign-in form if required. A button interaction in the workspace also checks for a known disconnected session, and a provider read that detects sign-in expiry prompts reconnection while the workspace is open. Complete any Cloudflare verification in the app-owned COMC window. **Settings → Connect COMC** remains available for manual sign-in. The sidebar displays whether the session is connected, connecting, or disconnected.

**Inventory** has **Refresh COMC inventory**. **Scan** holds the manual sync, resume, and saved progress controls. The legacy desktop hourly watch remains disabled. Player schedules are separate and off by default. **Sales Index** opens saved public sales, listing filters, and catalogue tools. **My COMC History** is reserved for personal COMC purchases, sales, and balance.

The native WebKit profile lives under `comc-watch-browser` in the desktop data directory. Rebuilds and restarts reuse its cookies with the same app identifier and data directory. Use **Reset COMC session** in Settings to start a fresh session. On systems with the NVIDIA driver loaded, Overlay Forge disables accelerated compositing and Skia GPU painting workers at startup to avoid renderer crashes.

In **Settings**, **Remember COMC password** opens a native Zenity dialog and stores the credentials in GNOME Keyring. **Use saved COMC password** fills and submits the form in the app-owned window. **Forget COMC password** removes the keyring entry.

To diagnose a stalled sign-in, fully quit the desktop app and start it with `OVERLAY_FORGE_COMC_TRACE=1` in its environment. For a development checkout on Ubuntu, run `OVERLAY_FORGE_COMC_TRACE=1 npm run tauri -- dev` from the repository root. The first automatic sign-in or explicit **Connect COMC**/**Use saved COMC password** action captures one attempt, including the homepage session check that follows sign-in. Capture goes to standard error or the local service journal for a supervised preview. Filter for `comc-wire`. If verification stalls, wait for a 30-second pending snapshot or close the COMC window to record the requests that were still pending. Start a new app process for another capture.

Each line gives elapsed time since capture began. Requests keep the same number across redirects, with a suffix for each redirect step. A completed resource can still have an HTTP error status. The trace includes WebKit's observed method and status, selected validated headers, recognized routes on the COMC and Cloudflare challenge hosts, and fixed markers from selected challenge or error HTML. Other hosts and dynamic URL values are masked. Cookies, credentials, token headers, outgoing bodies, and raw response bodies are excluded. Connection checks started on their own and background scans are outside the trace.

To show the existing saved Hockey Cards data in the desktop app, set `OVERLAY_FORGE_HOCKEY_INVENTORY_DATABASE`, `OVERLAY_FORGE_HOCKEY_SALES_DATABASE`, and `OVERLAY_FORGE_HOCKEY_MARKET_SNAPSHOT` to the same private absolute paths used by the browser service. Set `OVERLAY_FORGE_HOCKEY_MARKET_RECENT` to the latest browser market capture if available. These native views read the saved data.

The desktop watch history defaults to `comc-watch/comc-market-watch.sqlite3` in the app-data directory. The existing digest remains readable on Home. To read a shared digest, point `OVERLAY_FORGE_COMC_WATCH_DIR` at the browser server's absolute private `data_dir` and run both apps as the same Ubuntu user.

### Hourly COMC watch

On the Ubuntu loopback browser server at `http://127.0.0.1:3000`, use version 0.6.0 or later of the unpacked **Overlay Forge COMC Read-only Probe** in your primary Brave profile. Sign in to COMC and Overlay Forge, leave the Overlay Forge tab open, and turn on **Hourly COMC watch** in the extension popup. Allow the local connection if Brave prompts. The first complete run seeds a baseline. Later runs follow the first 10 Recently Added Hockey pages filtered to Rookie Card (RC) and Serial Numbered. Keep Ubuntu awake and Brave running. The monitor can be off.

The digest opens in Overlay Forge when unread changes arrive. It lists products and conditions first observed by the watch, plus lower USD fixed asking prices for the same product and condition when COMC shows 99 or fewer available copies. Unknown copy counts stay visible on first-seen alerts. Observation times are scan times. Use **Mark these reviewed** to clear the alerts you've read, or **Review later** to keep them unread. The hourly job reads visible listing pages. Saved sales are available separately under **Hockey Cards → Sales History**.

A COMC sign-in prompt, challenge, access denial, or incomplete scan pauses the job. Check the extension popup, restore COMC access directly in Brave, and re-enable the watch. If only Overlay Forge's session expires, Brave holds up to 24 complete scans and uploads them in order after you sign back in. A full queue pauses further scans until delivery resumes. Scan and unread state use the private `data_dir/comc-market-watch.sqlite3` database. Alert coverage is limited to cards observed on the first 10 pages during completed scans.

### Configure Hockey Cards

Set `hockey_inventory_owner_email` to the owner's approved Google email to enable the **Hockey Cards** tab. If the setting is omitted, browser access is disabled. The optional `hockey_inventory_database` points to an existing compatible product SQLite file. Without it, the service saves browser inventory snapshots to `comc-browser-inventory.sqlite3` in `data_dir`. An explicitly configured database is read-only. On Ubuntu the file must be private to the service user (chmod 600) and outside the frontend directory. Keep it separate from Media, browser access, and the desktop host database.

From **Hockey Cards**, open COMC Inventory Manager and sign in on COMC. In Brave DevTools under **Network**, record each page with **All** selected, search empty, and the same sort and page size. Export a sanitized HAR and choose **Import inventory HAR**. A partial snapshot shows the cards it captured when no complete snapshot is saved. A complete snapshot takes priority.

### Refresh inventory from the Ubuntu desktop app

In native Overlay Forge, sign in as the administrator. Open **Hockey Cards** and let the automatic connection check complete; use **Connect COMC** for manual sign-in if needed. Open **Inventory** and choose **Refresh COMC inventory**. The app uses its existing COMC session and starts reading as soon as the Inventory Manager form loads. It shows the count after a complete scan of up to 25 verified pages. A page-load error or interrupted scan leaves the previous complete snapshot available. Use **All** with an empty Inventory Manager search.

The desktop app saves to `comc-inventory/comc-browser-inventory.sqlite3` under its app-data directory. To reuse the browser service’s saved inventory, set `OVERLAY_FORGE_COMC_INVENTORY_DIR` to the absolute private `data_dir` from the browser service configuration. Both must run as the same Ubuntu user. This shares the browser service’s default inventory database. If the browser service uses an explicitly configured read-only `hockey_inventory_database`, the native writer uses its separate capture store.

### Read inventory directly from Brave

Sign in to Overlay Forge at `http://127.0.0.1:3000`, then sign in to COMC and switch to a `www.comc.com` tab. In the optional **Overlay Forge COMC Read-only Probe** extension, choose **Read COMC inventory**, then choose **Save to Overlay Forge**. The first save asks for local browser permission. Saving continues in the background if the permission prompt closes the extension popup. Refresh Hockey Cards to load the saved snapshot. The extension reads the Inventory Manager pager in your existing COMC session and sends only validated inventory fields to the local importer. It stops on a repeated card, unexpected page, or after 25 pages. The scan result stays in browser session memory if the popup closes. Verified pages can be saved as partial when the scan stops early.

To prepare the unpacked extension from an Overlay Forge checkout with Node dependencies installed, copy `manifest.json`, `popup.html`, `popup.js`, and `worker.js` from `scripts/comc-brave/` into a private directory. Run this from the host repository root, replacing `/path/to/extension` with that directory.

```sh
npm exec --offline -- esbuild scripts/comc-brave/read.js scripts/comc-brave/sales.js scripts/comc-brave/market.js --bundle --format=iife --outdir=/path/to/extension
```

In `brave://extensions`, enable **Developer mode** and choose **Load unpacked**. Select the extension directory. Use the extension’s **Reload** button after updating its files.

### Saved sales

On Ubuntu desktop, sign in to the app as administrator and connect COMC. **Hockey Cards → Sales History** opens with the database-wide saved sale-row and card counts, which refresh while the view is open. Select a card to see its individual dated prices; the dropdown shows the 50 most recently sold cards, and a COMC card URL or catalog ID can retrieve any saved card. Choose **Read Recent Sales** to open that card in the app's private COMC session. It follows the table's pager, then saves dated USD prices to the configured `OVERLAY_FORGE_HOCKEY_SALES_DATABASE`. Later pages are parsed without running their scripts. The button reads one card at a time. Errors distinguish the card page from pagination.

### Player watchlist and discovery

Open **Hockey Cards → Watchlist** as owner in the Ubuntu app or its paired browser. The signed-in Ubuntu desktop runs the scanner through the existing COMC session. The browser service alone cannot run scans.

1. Open **Edit players, tiers, costs and schedules**. Use full player names and explicit aliases. Choose one tier, optionally override either limit and add exact filters. Leave filters blank for all seasons and sets. Superstar starts at US$4.50–$5.50 and Lower tier starts empty at US$2.50–$5.00. Set equal limits for an exact cost.
2. Enter the extra buyer cost per card if known, including zero when confirmed. Otherwise eligibility uses the displayed USD ask and profit stays blank. With a confirmed amount, both eligibility and estimated profit use the total cost. The estimate deducts the selling fee once from the median, initially 5%. It measures store credit before withdrawal. The initial strong-candidate thresholds are three comparable sales in 30 days, US$2 profit and 25% ROI.
3. Choose **Save watchlist**, set the page bound and choose **Scan watchlist**. The approved source offers all-year Buy Now Recently Added pages. The scanner combines those pages with saved marketplace listings and applies player and price criteria locally before detailed sales reads. Coverage is limited to those sources. No player endpoint or complete live catalogue is assumed. The same signed-in card page used for Recent Sales supplies the visible Buy Now prices for that condition. The scanner reuses a check only when sales and verified listings are both recent (24 hours by default) and the indexed ask and copy count still match.
4. Open **Watchlist results**. Filter or sort all eligible cards, copy top rows, view saved sales or open a card for manual review. Expand **all prices** to see the check time and copies at each price. Only the first card page is counted. The lowest verified ask determines eligibility and scoring. Sold-out and out-of-range cards drop out. If verification fails, confirm the indexed price and availability on COMC. **Refresh results** reloads saved data. Auction listings are excluded. Recent Sales lacks an independent transaction mechanism field. Only matching sources and verified conditions qualify and confidence is capped at medium. No automatic purchases, offers, listings or price changes occur.
5. Schedules are optional. Set an interval in hours and save. The desktop checks due times once per minute while signed in. Watchlist uses 25 pages when scheduled. Discovery requires **Enable discovery suggestions**, uses one page and considers at most the saved card limit in the lower price band. It excludes configured players and never adds anyone. Its interval must be at least 24 hours and four times the watchlist interval. Clear intervals and save to turn schedules off. Uncheck discovery to disable it. Pause and cancel an active run separately.

**Run report** shows the current scan number, progress, elapsed time, last success, retry and blocked counts and the latest 12 events. **Refresh status** updates the controls. Use **Refresh results** for local comparisons and exclusion counts. Reconnect or complete verification before manually resuming an access pause. The worker retries transient failures at most three times after 1.25, 3.75 and 7.5 seconds, respecting longer provider waits.

The worker, post-login recovery, timer, UI status and sign-in checks and local notices do not require any model. The existing optional Brave alarm remains independent. Past requests in chat to watch or resume scans do not install an application timer. No recurring model task was found in the scanner. The worker blocks and counts attempted host model calls on its thread. The report cannot observe independent applications or external automations. Use **Copy diagnostic summary** for a manual request such as “Diagnose the verification pause in scan #123 using this report once, then stop.” Detailed local tracing is described below.

### Sync COMC from the Ubuntu desktop app

In **Hockey Cards → Scan**, choose **Sync COMC** while signed into the app and COMC. The regular sync refreshes owned inventory, discovers Recently Added hockey listings from the 2020s, and checks Recent Sales for matched owned cards across supported sports and catalogue IDs first discovered during the run. New broad scans use Buy Now listings and COMC's default Available setting. New discovery runs default to 25 pages of 100 results each. The Scan page limit is selectable from 1 to 100 pages and is saved with the run. A resumed run retains its original limit and sales-activity rules. **Market only** runs the same broad search and skips owned inventory. **Full catalogue scan** is a separate legacy action covering the saved hockey catalogue and all resolved cards previously discovered by the sync.

Use **Targeted scans** to choose a year from 2020 onward, optionally select a locally indexed **Product** (for example, 2026–27 Upper Deck Series 1), and select the desired attributes, availability, and listing formats. Save named searches or run the editor on demand. Under **Saved searches**, choose **Run scan** beside a search to run it individually. Select multiple saved searches to run them together and optionally include the overall sync. Each targeted search uses the selected page limit per branch and refreshes sales for its matched catalogue IDs, including IDs already indexed. Match any runs the individual attribute alternatives; Match all sends the combined filter to COMC. Selected branches and any overlapping owned inventory share one deduplicated sales queue. **View results** combines matching saved cards from the catalogue, market, sales history, and owned inventory with saved scan listings, and **Browse** lists indexed products within the selected year. The standard Browse table focuses on fixed-price asks. An explicit Auction filter can include auction bids in targeted results. Each scan result shows the number of owned copies matched in the latest completed inventory sync, the five newest saved USD sales (date and price), and a price-over-time graph containing every saved USD sale for that catalogue ID. A market-only scan retains the latest inventory snapshot. The listing-price indicator compares the current ask or bid to the newest logged sale: green for more than $1 below, red for more than $1 above, yellow for a difference of $1 or less, and a rainbow colour wheel for a discount greater than 25% (which takes precedence). Scan results use the standard unmarked raw-card listing URL and a verified blank transaction **Grade & Notes** cell. Graded, marked-condition and unverified legacy sale rows remain saved and are available through **Include graded, marked-condition and unverified sales** in Saved Sales History. Raw scan comparisons, charts and price/activity evidence use verified unmarked raw rows only. A fresh sync records the transaction notes and rebuilds the eligible raw history. Individual and collection results include matching cards with older or missing sales, higher asking prices, and price deferrals. Comparisons use verified raw USD sales dated within the past seven days. Recent price comparisons rank from strongest discount to highest asking price, with unknown comparisons shown before higher asks. Saved catalogue matches require known evidence for attribute filters, and an auction or On Sale match requires a scan observation. The overall results view requires a recent verified sale and excludes price-deferred cards. Higher asking prices are shown in both views. The graph uses saved sales only and makes no extra COMC requests.

The desktop URL importer accepts HTTPS searches on `www.comc.com` from the following verified fields. It normalizes pasted sort, display and paging choices to the scanner's own settings. Unsupported fields produce a validation error. A pasted URL must be applied or cleared before starting a scan. Product-scoped scans validate returned catalogue links against the selected product family or exact set; an unrelated card pauses the scan before it can enter the sales queue.

| Field | Supported form | Behavior |
| --- | --- | --- |
| Category | `/Cards/Hockey/2020s`, `/Cards/Hockey/2024` | 2020s or one year |
| Product or set | `/Cards/Hockey/2026-27_Upper_Deck_Series_1`, `/Cards/Hockey/2024-25/Upper_Deck_Series_1_-_Base` | Product family or exact set/parallel; URL import can select a product before it is locally indexed |
| Sort | `sr`, `ss` | Scanner uses Recently Added, also applied if omitted |
| Attributes | `_RC`, `_AUTO`, `_SN`, combined e.g. `_RC_AUTO_SN` | Rookie Card, Autographed, Serial Numbered; multiple native attributes match all |
| Availability | default, `os` | Available, On Sale; selecting both includes Available |
| Format | default, `fa`, `fb` | Buy Now by default, Auction when selected, or both when explicitly checked |
| View and page size | `vDetails`, `vText`, `i100` | Scanner uses Details and 100 listings per page |
| Page | `p2`, etc. | Imported search begins at its own saved checkpoint |

Other sports and decades, other attribute types, player/team/seller/condition filters, alternate availability or sort options, other page-size tokens, and query parameters are outside the supported importer. An explicitly selected auction search can use COMC's promotional auction listing links. The scanner reads its catalogue ID from the result and uses an already saved exact card link where possible. If needed, it resolves the card link from the auction detail in a separate paced step. Bid observations keep the auction link and do not become fixed-price asks. Automated COMC reads disable image loading.

The native app runs one COMC sync job in the background after you choose a scope. Leaving Hockey Cards or closing its view does not stop the job. **Pause after current step** saves the stop intent and allows the current read to finish. Pausing interrupts a retry wait. An active job interrupted by an app restart resumes its saved scope after the administrator session is restored. A job that was explicitly stopped stays paused until **Resume COMC sync** is selected. After pausing in any phase, **Cancel scan** retains saved captures and archives unchecked regular sales references. It makes a new scan available while leaving the unfinished references out of the next regular queue unless they qualify through its normal owned or discovery work. A later targeted scan can revisit them.

Sync progress separates Recently Added pages read from card sales checks and sale rows added during the run. Expand **Per-search progress** to see individual search counts, checkpoints, and COMC links. The listing phase saves its stop reason and checkpoint match count so they remain available after closing or reopening the app. Saved Sales History shows the configured database’s total across all cards, including when a single card is selected.

Each unique normalized search has its own first-page checkpoint. A later broad scan stops when it finds at least 95% of the previous checkpoint, rounded up, or reaches the end, repeats a page, or reaches the selected page limit. The targeted branches refresh through their page bound to capture the current scoped results. All branches save their progress separately, and a paused run resumes its saved plan even if a named profile is edited. An earlier implicit mixed-format broad run retains its captured fixed-price results and skips auction-only resolution and sales work after upgrading. The next native Buy Now scan establishes its own checkpoint. Market discovery uses a US$1–$250 inclusive recent-sale range. When the newest complete sale date has prices entirely below $1 or entirely above $250, the sync saves verified evidence, skips deeper pagination when possible, and marks the card with the reason and a seven-day recheck date. If the card is encountered again before that date, a fresh verified exact-card deferral is excluded when building the sales queue. The discovery deferral is counted separately without a COMC request or an extension of the recheck date. A newer conflicting saved observation invalidates the deferral. A sale within the range or an unknown or ambiguous price remains eligible for normal checks. Owned-card and full-catalogue sales reads continue normally, and manual card-level reads are available. View results hides cards with verified below-$1 or above-$250 evidence before pagination, including when a recheck is due. Product browsing retains the saved card details and Scan progress shows the deferral counts. A newer conflicting sale can restore the card to search results.

**Sales activity** settings apply to market discovery. The inactivity threshold and cooldown are independently selectable, initially seven days each; set the threshold to zero to disable it. A verified card with no recorded sales has its own configurable cooldown, initially seven days (zero disables it). The optional minimum completed-sales count and its lookback allow narrower checks for frequent traders. If the newest page establishes that the card is outside these rules, the reader saves the observed evidence and original check date. An unexpired eligible activity deferral is excluded before queue construction. Changing the settings re-evaluates saved evidence against the selected rules. The 7- and 30-day sales counts in Browse distinguish a complete period from a lower bound when the newest page covers only part of the period. Unknown sales activity remains eligible. Regular owned-card and full catalogue checks, and explicit manual card reads, bypass the activity rules. Each background check reads only the newest Recent Sales page for that card, including when a paused run resumes. Background sales checks fetch the authenticated card HTML in the existing COMC browser and parse it without navigating, or open the first card normally when the view needs a COMC origin. A confirmed verification challenge switches that check to the interactive browser flow, after honoring any provider wait. Explicit card reads retain the existing browser navigation and deeper-history workflow. The sync retains previously saved sales and keeps the verified history checkpoint when the newest page provides only partial coverage. A newest sale date or activity period with incomplete coverage cannot establish a price or low-volume exclusion. Use the card-level Recent Sales or Card Index workflows to fetch older sales. Equal date and price rows retain their observed counts. A broad scan with a market gap retains its previous checkpoint. Owned copies use verified card-variant links from their Inventory Manager row or a dashboard entry with the same Item ID. Copies without a usable link fall back to their item page and remain visible as unmatched if that lookup fails. A verification failure pauses the sync. **Resume COMC sync** continues saved progress after a stop or sign-in prompt. Recoverable navigation or reader timeouts, temporary SQLite contention, and HTTP 408 or any 5xx on a required COMC response retry the same pending step up to three times, immediately and after 1.25 and 7.5 seconds. A filtered search page with no parsed cards or auctions also retries the same page up to three times, waiting at least 7.5 seconds between attempts. COMC has returned misleading empty results for populated searches, so persistent empty pages pause the run with the affected search and page, preserve the previous completed search results, and require resuming after checking the search on COMC. A longer provider Retry-After takes precedence. The Scan view shows the reason, retry attempt, and next attempt time. Sign-in, verification, access denial, invalid responses, and exhausted retries pause with the saved checkpoint and reason. A successful step clears its ordinary retry count. A required response with HTTP 401 or 403 requests sign-in or verification. Other 4xx responses pause at the pending step with the exact status. HTTP 404 or 410 identifies an unavailable page and does not establish whether a sale occurred.

To diagnose a slow unified sync on Ubuntu, start the desktop app with
`OVERLAY_FORGE_COMC_SCAN_TRACE=1`. Filter its local stderr or systemd journal for `comc-scan`.
Each line includes a UTC Unix timestamp in milliseconds, the saved run start, a step ID, the phase,
and elapsed time within the step. Browser request IDs pair the request, HTTP status and resource
completion. Inventory and Recent Sales reader requests also report their own send and response times,
including pagination. Listing document timing, parser activity, SQLite commits and deliberate pacing
show where a step spent its time. Check the step result for progress counts, a listing checkpoint
gap or the Recent Sales read decision. The trace also records allowlisted HTTP headers for
COMC and Cloudflare requests, including Retry-After, numeric rate-limit parameters, dates,
cache and content metadata, Cloudflare identifiers, and request destination, mode, and site.
Reader response headers share the reader request ID; WebKit headers share the resource ID.
The trace uses redacted route labels and omits credentials, cookies, arbitrary headers,
request bodies, and page HTML.

When COMC sends a confirmed Cloudflare challenge during an interactive scan, Overlay Forge opens a COMC window for verification. A challenge timeout or HTTP denial stops the scan and shows the original HTTP status. If sign-in or verification remains blocked, choose **Reset COMC session** in the Hockey Cards controls. This closes the app's COMC windows and clears their private browser profile before opening sign-in. Use **Use saved COMC password** if you saved a password in GNOME Keyring. The reset preserves the saved password, inventory, sales, and scan checkpoints. Choose **Resume COMC sync** after sign-in.

On Ubuntu, sign-in and scan access failures and challenge outcomes are logged to the desktop application's journal as `comc-access` events. Entries include the phase, HTTP status when available, confirmed challenge flag, outcome, and elapsed time. The journal timestamps each event. These entries are available with detailed tracing disabled and omit URLs, cookies, and credentials.

Background COMC sales checks wait at least 50 ms after each successful step. Other sync steps, inventory pagination, and explicit Recent Sales pagination use a 100 ms base wait. Successful sync steps start at least 375 ms apart. Local Ubuntu preview runs can override the base waits with `OVERLAY_FORGE_COMC_SYNC_PACE_MS` (50–5,000 ms). An unset or invalid override uses the defaults. A longer provider Retry-After takes precedence.

HTTP 429 responses from COMC trigger a saved cooldown after the current sync step, including resource-level responses during a successful card read. The first cooldown is 1.25 seconds and doubles after consecutive rate-limited steps, up to 75 seconds, unless a longer provider Retry-After value applies. Scan shows the remaining time. After three automatic cooldown retries, another consecutive rate limit requires manual resume. A successful step with no 429 resets the backoff. Pause keeps the queue and any active cooldown for a later resume. Verified data from a successful step is preserved; a provider read that fails during rate limiting remains pending. Other HTTP 4xx and 5xx resource responses are recorded with their status and scan step. A background resource error leaves a successful card capture usable. Aborted or timed-out sales fetches and card-page HTTP 404 or 410 responses use the existing three automatic retries. If the retries are exhausted, Scan records the catalogue ID and reason and continues. A timeout is recorded separately from a confirmed missing card. A newly discovered broad-scan card that times out gets one later chance, up to 20 oldest outstanding cards per broad run. A successful read or a second skip clears that retry. Targeted-only scans never inherit this queue.

For a paired Recent Sales read comparison, start the Ubuntu debug desktop with `OVERLAY_FORGE_COMC_SALES_TRIAL=1` and `OVERLAY_FORGE_COMC_SCAN_TRACE=1` while the sync is paused. The existing owner-authenticated private Unix socket accepts the development-only `probe_recent_sales` action with `sourceUrl` and `fetch`. For each valid card URL, compare a normal navigation with a same-origin HTML fetch in the already signed-in COMC view. Warm the view with a navigation first and alternate the method order across cards. Both probes use the same one-page parser and configured pacing. They return read duration, page count, and rows without writing sales or advancing the sync. Any observed HTTP 429 uses the existing saved cooldown.

### Young Guns pacing baseline

On December 25, 2026, Young Guns run 48 finished 2,372 of 2,372 sales checks in 22 minutes 7 seconds, with 80 discovery pages, zero discovery gaps, and 12 new sale rows. Discovery and queue preparation took 90.2 seconds. Background sales checks used authenticated HTML fetch, a 50 ms base wait, and a 375 ms minimum interval between starts. No COMC 4xx or 5xx responses were recorded. Five non-COMC background requests returned HTTP 400.

**Waiting for COMC response headers was the largest measured delay.** The median was 334 ms out of 454 ms between sales-check starts. At the 90th percentile, the header wait rose to 533 ms.

| Sales timing | Median | 90th percentile |
| --- | ---: | ---: |
| Check start to next check start | 454 ms | 686 ms |
| Check start to fetch | 5 ms | 6 ms |
| Fetch to COMC response headers | 334 ms | 533 ms |
| Response headers to complete HTML text | 13 ms | 59 ms |
| Parse and return sales result | 6 ms | 8 ms |
| Save the result | 11 ms | 13 ms |
| Pacing through step completion | 54 ms | 55 ms |

The TCP-header capture covered all sales checks and saw 17 new connections, with a median 16.1 ms from SYN to SYN-ACK. Most sales checks reused an existing connection. The capture used one 9.45 MB file without rotation.

#### Windows tunnel follow-up

The owner started Young Guns run 49 from the Windows browser over the existing SSH tunnel and confirmed it finished. The Ubuntu worker completed 2,372 of 2,372 sales checks in 23 minutes 33 seconds, with 80 discovery pages, zero discovery gaps, and four new sale rows. Discovery and queue preparation took about 96 seconds. The trace recorded three non-COMC HTTP 400 responses and no COMC 4xx or 5xx responses or rate-limit cooldowns.

| Run 49 sample | Median between check starts | Median fetch to response headers | Median HTML body download |
| --- | ---: | ---: | ---: |
| Overall | 468 ms | 338 ms | 2 ms |
| First 31 paired checks | 1,434 ms | 1,285 ms | 60 ms |
| Last 30 paired checks | 396 ms | 307 ms | 1 ms |

The run recorded 2,372 fetch timings. The overall medians use the 2,371 checks that have both a fetch timing and a following check start. The slow stretch appeared in the Ubuntu worker's own timings and subsided during the run. The tunnel carried browser controls and status updates. COMC requests originated on Ubuntu throughout.

The fetch-to-headers timer starts with the authenticated HTTP GET for the card page and stops when the browser receives the response status and headers. It includes network transit and the time Cloudflare and COMC take to start responding. Ubuntu observed a TCP round-trip estimate of about 14 ms on an established COMC connection during run 49. The much longer and more variable header wait accounted for most of the change in scan speed. These measurements cannot separate Cloudflare processing, COMC backend processing, and TLS setup on new connections.

#### Changes that reduced scan overhead

- Switched background sales checks from full-page navigation to an authenticated HTML fetch in the existing COMC session. The scanner parses the Recent Sales table from the returned HTML without loading image assets. The first table is embedded in the card page, and additional sales pages use a POST back to the same card URL. No rows-only endpoint was verified in this investigation.
- Reduced the sales-check base wait from 100 ms to 50 ms while retaining a 375 ms minimum between starts. In the preceding pacing trial, the median interval was 516 ms across 297 checks at 100 ms and 454 ms across the final 1,392 checks at 50 ms. Other sync steps retain the 100 ms base wait.
- Kept COMC error handling and checkpoint recovery in place. HTTP 429 triggers the saved cooldown and honors provider Retry-After. Other HTTP errors follow the existing status-specific handling. The scanner can resume from its saved checkpoint.

The 50 ms default remains in use. In the steady part of the Windows-triggered run, transferring the HTML took about 1 ms. Reducing the HTML payload would target that transfer time. A faster response from COMC would address the larger delay before the transfer begins.

### COMC card index

In the Ubuntu desktop app, **Hockey Cards → COMC Card Index** provides a manual, resumable read-only index. It searches COMC **All Items** for Young Guns and parallels from the five completed hockey seasons 2021–22 through 2025–26, plus hockey rookie and serial-numbered cards from Topps Chrome, Panini Prizm, Bowman Chrome, and Donruss Optic in the corresponding five years. Each verified COMC catalogue ID and variant gets its own record in the private database configured by `OVERLAY_FORGE_HOCKEY_SALES_DATABASE`. The index then opens each indexed hockey card through the same app-owned COMC session and saves its visible Recent Sales dates and USD prices. Previously saved cards and scope progress from other sports remain in SQLite, but catalogue discovery and sales reads for those sports are paused. It does not use paid 4 Year Sales, Brave, a scheduler, or marketplace write actions.

The reader requests 100 cards per page and uses Card # sort for searches of up to 100 pages. For 101–200 pages, it scans the first 100 pages in both Newest and Oldest order, preserving each pass in the same scope. These overlapping ranges cover the advertised results despite COMC returning blank pages after page 100. It stops without completing a scope if COMC reports more than 200 pages or changes the result count during a pass.

Choose **Start or resume indexing** while signed in to both Overlay Forge and COMC. The control processes bounded batches and shows verified pages, distinct cards, and sales reads. **Pause after current step** preserves progress. An initial Recent Sales card-page timeout is retried once after 15 seconds; if it repeats, that card is deferred for the current run so later cards can continue. A full paginated-read timeout is deferred without another immediate attempt. Deferred cards remain pending in SQLite and are retried by a later run. When COMC challenges a Recent Sales card page, the app allows its automatic verification to run in the background for up to 60 seconds. If it does not clear, the card stays pending and the index pauses with an explanation. Other unverified pages, filters, pagination links, or sessions stop the index for review. Counts describe what was verified, not a claim that COMC exposes every printed card or every past sale. The Recent Sales reader supports up to 999 pages and 20,000 rows per card and stops without saving a partial capture if it reaches a limit. The Saved cards view shows at most the 2,000 newest rows per card even when more are stored.

With the Brave extension loaded and local access granted, keep the signed-in Overlay Forge tab open. Open a card on COMC Hockey. The extension reads the card’s visible Recent Sales and sends the USD date and price rows to the existing owner-only importer. Overlay Forge selects the card by catalog ID and refreshes its history. Unpriced or empty history adds no rows. COMC shows the shared catalog sales table on graded listings. Overlay Forge records it under the catalog ID and retains the observed listing URL as evidence. The extension follows the Recent Sales pager sequentially and submits the verified pages together. Repeated scans add only new observations and retain identical legitimate sale rows. It stops if pagination cannot be verified or reaches the 999-page or 20,000-row limit. For an already-open card, choose **Read Recent Sales from this tab** in the extension popup. The extension popup reports the latest capture status. Reopen the COMC card after loading an updated extension or signing back in to Overlay Forge.

Use **Saved cards** or enter a COMC card URL or catalog ID to query saved sales. To add observations, start Network recording before opening a COMC Hockey card, then visit the **Recent Sales** pages consecutively from page 1. Export a sanitized HAR and choose **Import sales HAR**. Overlay Forge combines the captured pages for each card into one observation. A first-page-only capture imports the visible rows. A gap between captured pages prompts you to recapture. The browser extracts the displayed dates and USD prices locally and sends only those fields and the card reference to the signed-in server. The backend keeps one identity per catalog ID, stores individual sales separately, and deduplicates repeat imports.

Select **Hockey Cards** to search all words in the saved card titles or item IDs and combine that with a year, sale status, and a USD asking-price range. Sorting keeps the applied filters. Moving a collection from Windows requires a separately reviewed logical export and import plan.

Set `hockey_sales_database` to the existing private product-owned COMC sales history database and `hockey_market_snapshot` to a sanitized captured market JSON file to enable market research. Both files must reside outside the static frontend directory. The browser owner can combine Recently Added, a hide-at-copy-count threshold, a fixed-price-only filter and a minimum asking price. The view shows the capture time and keeps unknown copy counts visible. **Refresh Market** opens the Recently Added results in a temporary COMC tab in Brave. The tab closes after the new snapshot is saved. It updates the first result page and reapplies the current copy threshold, auction filter, and minimum USD price. The backend keeps the latest verified refresh in its private data directory and retains the previous snapshot when a refresh fails. Reload the extension to 0.5.1 and refresh Overlay Forge to enable the direct tab handoff. Verified COMC card URLs and catalog IDs open saved sales. The owner-authorized backend validates and saves the rows sent by the Brave extension.

## Local LLM Chat on Ubuntu

The Ubuntu runner is Ollama with the installed model tag `qwen3:8b`. The server calls Ollama at `http://127.0.0.1:11434/api/chat`. Keep port 11434 bound to Ubuntu loopback and forward only Overlay Forge through SSH. Edge uses Overlay Forge's own origin for every chat request. Prompts and replies stay in the open browser tab's memory and go to the local runner for inference. Overlay Forge does not log prompt text or save transcripts. Each request carries up to six recent exchanges for context. **New Chat**, a reload or sign-out clears the transcript.

To enable chat, set `local_llm_owner_email` in the server JSON to the owner's approved Google email. The server requires the usual approved, Google-subject-bound session and its Origin and CSRF checks. Only that configured owner gets the navigation entry and can send prompts. Omitting the field disables chat. Media approval remains the same.

For the deployed port 3000 service, use the existing Windows SSH tunnel and open `http://127.0.0.1:3000/` in your regular Edge profile. Sign in as the owner and select **Local LLM Chat** beside **Media**.

### Isolated SSH preview

From the Overlay Forge checkout on Ubuntu, use the installed Node and Rust toolchains. Put the preview settings, data and build outputs in a private directory outside Git. Leave the running server's port, config, assets and data as they are.

```sh
preview=$(mktemp -d /tmp/overlay-forge-local-llm.XXXXXX)
./node_modules/.bin/tsc
./node_modules/.bin/vite build --outDir "$preview/dist"
cargo build --offline --manifest-path server/Cargo.toml --target-dir "$preview/target"
```

Create `$preview/server.json` with `bind` set to `127.0.0.1:3001`, `public_origin` set to `http://127.0.0.1:3000`, and `allow_http_localhost` set to `true`. Port 3000 in the browser origin preserves the Google Web client's registered callback. Point `google_client_file` at the existing private Web client JSON, `data_dir` at `$preview/data`, and `frontend_dir` at `$preview/dist`. Set `local_llm_owner_email` and omit `media_database` to give the preview its own empty library. Substitute the actual preview directory in JSON paths.

```sh
"$preview/target/debug/overlay-forge-server" --config "$preview/server.json" approve <owner-email>
"$preview/target/debug/overlay-forge-server" --config "$preview/server.json" serve
```

Add a local forward for Windows `127.0.0.1:3001` to Ubuntu `127.0.0.1:3001` using the same SSH host. If your existing SSH session cannot add a forward, open a PowerShell window and run the following alongside it.

```powershell
ssh.exe -N -o ExitOnForwardFailure=yes -L 127.0.0.1:3001:127.0.0.1:3001 robolinux@10.0.0.18
```

Open a separate Edge profile from another PowerShell window. The address bar stays at the OAuth origin while this profile sends its traffic through the preview forward.

```powershell
& "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe" "--user-data-dir=$env:TEMP\OverlayForgeLocalLlmEdge" '--host-resolver-rules=MAP 127.0.0.1:3000 127.0.0.1:3001' 'http://127.0.0.1:3000/'
```

Sign in with the configured owner, select **Local LLM Chat**, and send `Remember cedar-74619. Reply READY.` Then ask for the exact string in the same chat. Expect Qwen to recall it. **New Chat** clears the transcript. If Ollama cannot be reached, the chat reports how to check it and keeps the draft available to retry.

## Access and validation boundaries

Google code flow uses single-use, browser-bound state, PKCE and nonce; signature verification is shared with desktop authentication and checks issuer, audience, authorized party, times and email authority. Browser sessions are independent from desktop profiles. Only hashes of opaque session identifiers are stored in `browser-access.sqlite3`; session cookies are HttpOnly, SameSite=Lax and Secure for HTTPS. CSRF tokens stay in memory and every HTTP command requires the exact Origin and CSRF header. Sessions expire after eight hours or one hour without authenticated requests. Restarting the server retains valid sessions; unfinished sign-ins expire and must restart. Logout removes the local browser session; it does not sign out of Google. Google logout/revocation is not polled.

Code review, frontend build and headless/native compile checks are recorded in the PR. Tests not run (rapid-development policy). Real Google sign-in with the Web client, public TLS/proxy deployment, approved/denied/revoked account behavior, multi-browser sessions and Ubuntu runtime behavior require owner acceptance after configuration. Earlier native Google sign-in validation does not establish Web OAuth validation.
