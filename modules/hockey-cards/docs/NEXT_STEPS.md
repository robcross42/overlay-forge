# Next steps — API verification handoff

Current work (November 8, 2026): issue #85 adds local HTTP diagnostics and explicit read-only COMC Collection Sync; issue #56 removes manual COMC currency selection while preserving legacy currency provenance. See [COMC operation and acceptance](providers/COMC.md) and [logging boundaries](ARCHITECTURE.md#local-diagnostics). Native live collection coverage, manual external price edits, minimized operation and session persistence require separate evidence; passing fixtures alone do not complete that acceptance. No marketplace writes or release packaging are authorized by this milestone.

The September handoff below is retained as historical context; its branch/PR and provider-availability statements are not current status.

Updated 2026-09-08. Resume here when eBay developer verification arrives, hopefully September 9; approval timing is outside the project. This describes the current development branch, not a new release.

## First priority: the initial live Buy It Now check

**No automatic eBay price check has run. No background eBay scanner is active.** The owner created a developer account; verification and usable production credentials are pending. Implemented code and passing fixtures do not establish live access.

1. Check the eBay developer account's verification status and obtain the **Production Client ID and Client Secret**, with Browse access. Sandbox credentials produce test data and must not be used as collection price evidence. Account verification may not by itself resolve every production-access requirement.
2. Keep credentials out of chat, screenshots, source files and commits. Stop the currently running development app with Ctrl+C in its terminal.
3. From the existing development checkout, run:

   ```powershell
   cd C:\Dev\Repos\hockey-card-companion
   .\scripts\start-market-dev.ps1
   ```

   The script prompts for Client ID and a hidden Client Secret, then launches the app. It configures only the current process/child app and restores the previous environment when the app stops. Keys are not saved for future launches; use this script again when needed. No release build or installer is needed.

4. Open **Collection → Refresh Buy It Now prices**. With configured production access this starts the initial API scan of all currently owned e-Pack templates, regardless of the displayed filter/page. Expect progress. Cancel if access is rejected or results look wrong; preserve completed results and the error category without copying tokens or raw authentication responses.
5. Click a card image/name. Confirm the exact title/variant, item price, currency, observation time and listing URL against eBay. Results are **unverified asking-price candidates**, sampled up to 50 per query, not sold prices or a confirmed market value. Shipping/tax are excluded from item amounts; unknown shipping remains unknown.
6. Verify cancellation and a repeat scan, then restart and confirm saved research remains. Record actual live/owner outcomes in issue [#3](https://github.com/robcross42/hockey-card-companion/issues/3) and [validation](VALIDATION.md). Only claim live pricing after this succeeds.

If the button still opens **Refresh from saved listings**, the app has no configured keys. That dialog is a manual CSV import, not a live fetch. It does not satisfy the requested automatic check. Do not spend time manufacturing a CSV as a prerequisite for the API scan.

Official references and current adapter limitations: [market research](providers/MARKET_RESEARCH.md). eBay sold-history access is separately restricted; ordinary Browse access does not unlock it. COMC and other automatic sources remain unverified/unavailable. Keep sources free; no paid subscription or purchase is authorized.

## Required follow-ups

- **Fix the no-API experience (#33):** separate **Import saved prices** from **Refresh Buy It Now prices**. Show a clear awaiting-API/setup state and an explicit idle/running/completed/failed status. The current manual-import fallback behind Refresh confused the owner and is not accepted as automatic functionality. This handoff records the correction; it does not implement it.
- **Automatic e-Pack sign-in (#37):** issue created only, not implemented. Reuse saved DPAPI credentials once on startup, handle OTP/offline failures, and respect logout/Delete PII. Do not add automatic collection/image synchronization as a side effect.
- **Image cache (#29/#14):** owner confirmed collection sync (10 pages, 290 templates). Earlier all-image failures were traced to a missing database column; the schema-v5 repair and regression tests passed. The agent previously fetched two real images successfully in an isolated test. Successful owner completion of all 580 image downloads/offline viewing has not been confirmed. Validate that remaining gap once; do not ask for the already accepted collection sync again.
- **Current collection navigation (#35):** implemented on the branch: Collection opens e-Pack cards; Manual inventory/Manual pricing retain their separate data. The zero manual count did not mean imported cards were lost. Confirm this corrected navigation during the next app run; no resync needed.
- **Full UI redesign (#24):** remains deferred. Speculation/EV stays separate from market prices. No release executable/installer builds unless explicitly requested.

## Delivery status

All five feature PRs below were open with passing Windows validation when checked on September 8. They form a dependency stack; main does not yet contain them. Keep using this development checkout until the stack is merged. A merge pass must respect required review/CI and retarget/reconcile each child after its parent; do not blindly merge children into temporary parent branches.

| Order | PR                                                                 | Change                                         | Remaining acceptance                         |
| ----- | ------------------------------------------------------------------ | ---------------------------------------------- | -------------------------------------------- |
| 1     | [#28](https://github.com/robcross42/hockey-card-companion/pull/28) | No executable/installer builds in ordinary CI  | Delivery review/merge                        |
| 2     | [#30](https://github.com/robcross42/hockey-card-companion/pull/30) | e-Pack collection, images, schema repair       | Owner image-cache check                      |
| 3     | [#32](https://github.com/robcross42/hockey-card-companion/pull/32) | Search text export and eBay research adapter   | First live production API check              |
| 4     | [#34](https://github.com/robcross42/hockey-card-companion/pull/34) | Buy It Now refresh/card details and CSV import | API check; correct misleading fallback (#33) |
| 5     | [#36](https://github.com/robcross42/hockey-card-companion/pull/36) | Default owned collection/manual pricing scope  | Owner navigation check                       |

Latest implementation local validation: 29 frontend tests and 54 Rust tests passed (four explicit live/native observations ignored); frontend version/format/type/build, Rust fmt/check/Clippy, audit and whitespace checks passed. This is separate from owner acceptance. Branch protection is unavailable under the current private-repository plan; passing CI and documented self-review are enforced procedurally. This documentation request does not merge anything.

Dependency maintenance is separate: PRs #10/#11 have passing CI; rusqlite update #9 has failing CI and needs investigation before any merge. Do not mix that work into initial API validation.

For ordinary use without eBay configuration, run `npm run desktop` from the same directory. The development server uses port 1447. Close the app and Ctrl+C its launch terminal to stop it. No app/server was started by the agent for this handoff.
