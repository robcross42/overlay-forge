# Sidebar and Hockey Card Companion UI plan

Status: owner-approved requirements, recorded 2026-12-16. Implementation is pending.
This document captures the owner's annotated Ubuntu screenshot and subsequent decisions.
It does not assert that the current app already behaves this way. Use these requirements
against the current Ubuntu source; the screenshot's build need not match the Windows checkout.

## Host navigation

- Keep the primary sidebar permanently collapsed into a narrow navigation rail.
- Remove the expand/collapse arrow and expanded-label mode.
- Use intuitive graphical icons or uppercase letters for navigation. Exact symbols remain an implementation choice.
- Keep this rail static and unscrollable for now. Revisit space and scrolling only when more modules require it.
- Clicking a module opens its own secondary sidebar immediately to the right of the primary rail.
- Use the secondary sidebar for module sections and appropriate controls, freeing the main working pane from the current general-purpose button collection.
- The explicit pane exceptions below take precedence: Inventory refresh remains in Inventory, and the existing scan controls/progress block moves together into Scan without a layout redesign.

## Hockey Card Companion secondary sidebar

At the top, show only COMC connectivity:

- Green bubble with `Connected`.
- Red bubble with `Disconnected`.

Keep the text as well as the bubble. Move hourly-watch status into Scan.

Provide these sections in this order:

| Section | Purpose and contents |
| --- | --- |
| Inventory | Card inventory and a manual refresh button within the Inventory working pane. |
| My COMC History | Log all of the owner's COMC purchases and sales, with details of the money in the owner's COMC account. |
| Sales Index | A graphical database interaction tool: set filters and query saved data to find prices matching the owner's conditions. Exact filters and query layout have not yet been specified. |
| Scan | Scan/sync controls, progress and details, and the disabled periodic-watch control and its status. |
| Settings | COMC login, session reset, and the three existing saved-password buttons. |

Replace the current tab row with this section navigation. Remove Market and COMC Card Index
as separate destinations; the owner considers them redundant under the new organization.
My COMC History replaces Sales History as the broader personal transaction/account destination.
Sales Index is the price-research destination. Removing destinations does not authorize deleting
their stored data or useful underlying data-access functionality.

## Inventory

- Keep the COMC inventory heading with its inventory content.
- Keep an actual `Refresh COMC inventory` button in the Inventory pane, rather than moving it into the sidebar.
- This is an occasional manual action, especially after a purchase when the owner needs the new card data immediately.

## Scan

Move the entire existing sync controls and progress/details block into this section.
Keep its controls, content, and layout as they are for now; a later change can rethink the layout.
This includes:

- `Resume COMC sync` and `Stop after current step`.
- Current scan phase, counts, pending work, unchanged/no-sales results, and new sale-row counts.
- Unmatched-card information and expandable unmatched item IDs.
- Last saved progress and checkpoint messages, including failure/recovery information.

Move `Enable hourly watch` here, but keep the control visibly disabled and disable its
functionality. Periodic scanning must not run or be re-enabled through another execution path,
including an already-saved hourly-watch setting. Show hourly-watch status here, accurately
indicating that periodic scanning is disabled pending redesign.

The owner reports that scans currently take too long to finish hourly. Rethinking periodic
scanning is deferred; this plan does not request a replacement interval, scheduler, or speed improvement.
Preserve the existing manual scan/sync workflow except for the explicit red-item removals below.

## Settings

Move COMC login/session management here, including `Reset COMC session`.
Keep these as three separate buttons with their current behavior:

- `Remember COMC password`
- `Use saved COMC password`
- `Forget COMC password`

The red-marked `Saved COMC sign-in` heading is removed; its password actions remain in Settings.
Preserve the established credential storage and handling boundaries.

## Red-marked removals

Remove these visible elements rather than relocating them:

| Element | Scope |
| --- | --- |
| Open quick prompt | Remove the button shown above the Hockey Cards workspace. This does not request deleting the host's quick-prompt capability elsewhere. |
| COMC watch | Remove the heading and retire the current catch-all panel arrangement as its retained contents move to their sections. |
| Check COMC connection | Remove the button. Keep the connectivity indicator at the top of the secondary sidebar. |
| Scan now | Remove this button; retain the agreed existing resume/stop controls in Scan. |
| Saved COMC sign-in | Remove the heading, retaining its three password buttons in Settings. |
| Last completed scan timestamp | Remove this displayed line. Keep the separate last-saved-progress detail in Scan. |

## Implementation review checklist

1. Confirm the primary rail stays collapsed and unscrollable, and selecting a module displays its secondary sidebar directly beside it.
2. Confirm Hockey Card Companion has exactly the five specified sections, in order, with connectivity text and a matching bubble at the top.
3. Confirm all red-marked elements are absent and the former tab row is replaced by secondary-sidebar navigation.
4. Confirm Inventory retains its manual refresh button in the working pane.
5. Confirm Settings retains session reset and all three separate password actions.
6. Confirm Scan contains the unchanged resume/stop and progress/details block, including unmatched items and saved/checkpoint information.
7. Confirm periodic scanning stays disabled, including with a previously enabled saved setting, and its disabled control/status appear only in Scan.
8. Confirm My COMC History covers purchases, sales, and account funds, and Sales Index supports graphical filtering/querying of stored price data.

These are future implementation acceptance criteria. No app behavior was implemented or
runtime-validated by the documentation change that introduced this plan.
