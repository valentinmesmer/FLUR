# Plan: mobile-first redesign

Status: implemented on branch `feat/mobile-first-redesign` (2026-11-30). Working plan for the redesign on branch `feat/mobile-first-redesign`, reviewed once (Fable advisor review, 2026-11-30) and corrected. Binding results move into the concept docs ([brand](../concept/brand.md), [design system](../concept/design-system.md), [tiles](../concept/tiles.md)); this file can be deleted once the branch is merged.

> **Revision after user review (2026-11-30).** Superseded parts: the "Mehr" tab and the rail with nested admin sections (D1), flush panels on the phone (D3, D5 item 1) and the accent edges. Now: one sidebar from 900 px without top bar; on the phone a top bar, the areas as tab bar and the area's pages as a chip strip; bordered panels on every width; full-width pages; the host shows a module's name once (`PanelHostTitle`); table rows as entries on the phone; the calendar looks two weeks ahead. Binding description: [design system › Navigation](../concept/design-system.md#navigation).

## Goal

1. **Mobile first.** The phone (360–430 px, one thumb) is the reference layout; tablet, desktop and kiosk extend it.
2. **Navigation you never think about.** The same four destinations for everyone, a URL for every screen, the back gesture always does the expected thing.
3. **One set of components.** Every screen from the same few parts, with the same spacing, touch targets and states.
4. **A recognisable look, not a generic one.** A brandbook ([brand.md](../concept/brand.md)) and a list of concrete visual changes (D5).
5. **Widgets that answer one question per size.** The small size answers "now", the medium "today", the large "today, then what comes next". The calendar shows today first.

## Findings (code and the catalog at 375 px)

| Area | Today | Problem |
|---|---|---|
| Look | Every block (panel, state, tile, table) is the same rounded box with a border | "Card soup": nothing has a role of its own, which is what reads as generic. |
| Home grid | One column below 640 px | A `1x1` tile is a full-width box with one number; sizes chosen in the editor mean nothing on the phone. |
| Tiles | Lines in `text-lg`, label and summary in `text-md` muted, group heading muted text only | Rows look blown up on the phone (3 rows in a 1-high tile), header and groups have no visual weight. |
| Shell | Header (wordmark, flat name as hidden link, user menu); bottom bar Übersicht, Profil, Verwaltung (admins only), Menü | Bar changes with the role; two places for account things (user menu, menu sheet); no back link on sub-pages. |
| Admin on the phone | Section tabs (`AppNav variant="bar"`) scroll sideways and are cut off ("Einste…"); `TenantAdminLayout` hides them below 900 px | Sections are only reachable through the menu sheet. |
| Widget detail | A tap swaps the dashboard in place (`HomeScreen` state) | No URL: back leaves the flat, no deep link, reload loses the place. |
| Components | Controls 40 px, `Dialog` forms centred on phones, `DataTable` scrolls sideways | Below the 44 px touch target; actions far from the thumb; tables unreadable on phones. |
| Calendar tile | Figure = today's count; lines = everything not done in the next 14 days, lead = day | On a 1-high tile, later days crowd today out; there is no "today is free" answer. Entries are date-only (`starts_on`, `ends_on`, no time of day). |
| Docs | `design-system.md` head is corrupted (lines 1–22 out of order) | Fix while moving the identity parts to `brand.md`. |

## Decisions

### D1 Navigation and information architecture

```
Phone (< 900 px)                         Desktop (>= 900 px)
┌──────────────────────────────┐         ┌────────┬─────────────────────────┐
│ WG Sonnenweg ▾          (AM) │ top bar │ FLUR   │ WG Sonnenweg ▾     (AM) │
├──────────────────────────────┤         │        ├─────────────────────────┤
│ Montag, 30. November         │         │ Heute  │ Montag, 30. November    │
│ ┌──────┐┌──────┐             │         │ Module │ ┌────┐┌────┐┌─────────┐ │
│ │ 1x1  ││ 1x1  │             │         │ Profil │ │    ││    ││         │ │
│ └──────┘└──────┘             │         │ Verwal-│ └────┘└────┘└─────────┘ │
│ ┌────────────────────┐       │         │ tung   │                         │
│ │ 2x1 (full width)   │       │         │        │                         │
│ └────────────────────┘       │         │        │                         │
├──────────────────────────────┤         └────────┴─────────────────────────┘
│ Heute  Module  Profil  Mehr  │ bottom bar
└──────────────────────────────┘
```

- **Four fixed destinations** in a flat: `Heute` (`/t/[slug]`), `Module` (`/t/[slug]/m`: the flat's enabled module instances as a list, each row opens the module), `Profil` (`/t/[slug]/profile`), `Mehr` (sheet: flat administration for admins, flat switch, platform for global admins, source code, sign out). The bar is the same for every role. On the desktop rail `Mehr` is not needed: its entries are in the rail and the account sheet.
- **Top bar** (sticky): left the flat name with a chevron that opens the flat switcher sheet (a plain label with one flat), right the user's initials opening the account sheet. The wordmark is in the desktop rail and on `/me`, not in the phone top bar.
- **Back links**: `PageHeader` gets `backHref` (and a label); the `h1` stays in the page. Sub-pages (module page, admin sections, instance editor) set it.
- **Every module has a URL**: `/t/[slug]/m/[instanceId]` renders the module's `Widget` (title, back link to `Heute`, realtime, tenant timezone, loading / error / unknown or disabled instance states). Home tiles become links; back returns to the grid. `HomeScreen` gets the open behaviour from its host: the dashboard links, the kiosk keeps the in-place open with idle reset, the layout canvas and the catalog render tiles without opening.
- **Admin on the phone**: `/t/[slug]/admin` shows the sections as a list (row with chevron) below 900 px instead of redirecting; each section page has a back link to it. From 900 px the side navigation stays and `/t/[slug]/admin` keeps redirecting to `general` (client side, by breakpoint, is not allowed: the index renders the list on all widths and the side navigation from 900 px, so no redirect is needed).
- `/me` and `/admin` use the same shell with their own entries.

### D2 Home grid on the phone

- Below 640 px: **two columns**, row height `auto-rows-44` (unchanged), 12 px gap. Width `1` spans one column, width `≥ 2` spans both (a `col-span-2` class like the existing `row-span-2`), height as stored.
- No effective-size logic: the renderer already measures, so a `3x2` on the phone gets one column because 22 rem does not fit (`COLUMN_REM`); the detail of the stored size stays correct.
- Order: reading order of the layout; `grid-flow-row-dense` closes gaps next to `1x1` tiles.
- From 640 px the four-column layout of the editor applies as today.
- The home page starts with a **date line** ("Montag, 30. November") as its `h1`; the flat name is in the top bar.

### D3 Components (one pass over `components/ui`)

| Component | Change |
|---|---|
| tokens | `--spacing-control` 44 px under `(pointer: coarse)`, 40 px with a mouse, 56 px kiosk. Values of colours unchanged; names in brand.md. |
| `AppNav` | Bottom bar: four equal tabs, icon above label, current tab = accent icon and text + accent top edge. From 900 px vertical rail. |
| `PageHeader` | Optional `back: { href, label }`: a ghost link with arrow above the title. |
| `Panel` | **Flush on the phone**: below 640 px no side borders and no radius, full bleed to the screen edge (negative page gutter), separated by top/bottom hairlines; from 640 px the bordered panel as today. Header aligned with list rows. |
| `Dialog` | Below 640 px a full-width bottom sheet with sticky footer; from 640 px centred. Same API. |
| `Sheet` | Footer sticky on the phone. |
| `List`, `ListRow` | Row min height = `h-control`; optional `href` renders the row as a link with trailing chevron. |
| `DataTable` | Below 640 px rows render as stacked list rows (first column primary, others as label: value meta); same API. |
| `IconButton` | Hit area `size-control` (44 px on touch) even with the 20 px glyph. |
| `Tabs` | Full-width segmented on the phone. |
| `EmptyState`, `ErrorState` | No own border inside a panel (only standalone on a page). |

Catalog `/dev/ui` shows every changed part; check at 375 px and desktop, light and dark, standard and kiosk.

### D4 Widget detail concept

Each size answers one question; the time horizon grows with the size:

| Class | Sizes | Question | Shows |
|---|---|---|---|
| **S** | `1x1` | "Is there something now?" | One figure + caption |
| **M** | `2x1`, `3x1`, `4x1`, `1x2` | "What is today?" | Summary in the header; with ordered groups only the first group (today) |
| **L** | `2x2`, `3x2`, `4x2` | "Today, then what comes next?" | Groups in time order; later groups only with rows left over |

**Renderer: ordered groups.** The UI kit's `Tile` gets `groupFill?: "share" | "order"` (default `share` = today's behaviour; `module-sdk` unchanged, TL1 holds: the module still never reads the size).

- **TL12** With `order`, grouped sizes (two high, from two wide) fill the groups top to bottom in their order; a later group gets only the rows the earlier ones leave and is left out when heading and one line do not fit.
- **TL13** With `order`, ungrouped sizes (one high, and `1x2`) show only the lines of the first group, without heading.
- **TL14** A time-based module whose first horizon (today) is empty says so in `summary` and puts the next day with entries first, with the day as `lead` on each line ("morgen", "Mi"), so no later entry looks like today's. `message` stays for "nothing at all" and "unreachable" (TL7 unchanged).

Per module (only the calendar changes data; the others keep their content and get the new type scale):

| Module | S | M | L |
|---|---|---|---|
| Calendar | Open entries today (count), caption "heute" | Today's entries: primary = title, secondary = who, no lead. Today empty: summary "Heute nichts geplant", lines of the next day with entries, lead = day | Groups "Heute", "Morgen", "Nächste Tage" (next 7 days), `order` fill; today empty: groups start with the next day |
| Chores, transit, MVG, shopping, expenses, clock, analytics | unchanged | unchanged | unchanged |

Golden cases (into [tiles](../concept/tiles.md)): TLG13 `order`, groups Heute (5) and Morgen (3), 6 rows → Heute heading + 5 lines, Morgen left out; TLG14 same with 8 rows → Heute + 5, Morgen heading + 1; TLG15 `order`, `2x1` → only Heute's lines, no headings; TLG16 calendar tile, nothing today, one entry tomorrow → summary "Heute nichts geplant", line with lead "morgen".

### D5 Brand and the concrete visual changes

Identity, colour roles, voice: [brand.md](../concept/brand.md). What will look different:

1. **No card soup**: panels are flush sections on the phone; only tiles are boxes (they are buttons). States inside panels lose their extra border.
2. **Phone grid** with half-width small tiles (D2).
3. **Tile type scale for the phone**: lines `text-md` (primary) below 640 px, `text-lg` from 640 px and on the kiosk; label `text-sm` semibold muted, summary `text-sm` muted right; group headings `text-sm` semibold with a hairline above. More rows per tile, clearer header (TL9 updated).
4. **Date line** instead of the flat name as page title; flat name in the top bar.
5. **Bottom bar** with a clear current tab (accent top edge + accent icon/text), the same four tabs for everyone.
6. **44 px touch targets** on touch devices.
7. **Thumb-zone actions**: dialog forms open as bottom sheets with the primary action at the bottom.

## Work packages

All agents work in this checkout on disjoint files, run only their own Vitest files, and never run repo-wide format, lint or build (WP4 does that). New UI texts go into a per-package list in the agent's report; WP4 adds them to the catalogs where two packages share a file.

| # | Package | Owns | Model |
|---|---|---|---|
| WP0 | Brandbook, plan, `design-system.md` (fix head, move identity to `brand.md`), `00-index.md`, tokens (`--spacing-control` touch) | `support/docs/concept/{brand,design-system,00-index}.md`, `frontend/styles/tokens.css` | orchestrator |
| WP1 | Shell & navigation: `AppNav`, `PageHeader` back link, top bar, `Mehr` sheet, flat switcher, `/t/[slug]/m` and `/t/[slug]/m/[instanceId]`, tiles as links, `HomeScreen` open-by-host + phone grid, date line, admin index list, shell/view tests | `frontend/components/shell/*`, `frontend/components/ui/{app-nav,page-header}.tsx`, `frontend/components/view/{HomeScreen,Dashboard}.tsx`, `frontend/components/admin/tenant-admin-layout.tsx`, `frontend/app/t/[slug]/**` (except module pages of other packages), `frontend/app/kiosk/view/KioskView.tsx`, `frontend/messages/de/{shell,dashboard,views,admin}.json`, `frontend/components/shell/shell.test.tsx`, `frontend/components/view/view.test.tsx` | Sonnet |
| WP2 | Components: `Panel`, `Dialog`, `Sheet`, `overlay`, `List`, `DataTable`, `IconButton`, `Tabs`, `states`; their tests in a new `frontend/components/ui/components.test.tsx` | `frontend/components/ui/{panel,dialog,sheet,overlay,list,data-table,icon-button,tabs,states}.tsx`, `frontend/messages/de/ui.json` | Sonnet |
| WP3 | Widgets: `groupFill`, TL9 type scale, golden cases, calendar tile, `tiles.md` | `frontend/components/ui/{tile.tsx,tile.test.ts}`, `frontend/modules/calendar/**`, `support/docs/concept/tiles.md` | Sonnet |
| WP4 | Integration: `components/ui/index.ts` exports, catalog entries, `ui.test.tsx` fixes, format, lint, tests, build, check at 375 px and desktop, docs to *implemented*, Sonnet review | all | orchestrator + Sonnet review |

## Out of scope

Backend and API changes, new modules, chores/transit/other tile content, kiosk layout (it follows tokens and components), view editor redesign, e2e tests.

## Risks

- `components/ui` and `styles/tokens.css` are frozen contracts; they change here on the user's request. `module-sdk` stays unchanged.
- Flush panels must not break pages that place panels in a grid from 640 px (admin pages, module widgets): flush only below `sm`.
- Server render has no viewport: everything breakpoint-dependent is CSS only.
