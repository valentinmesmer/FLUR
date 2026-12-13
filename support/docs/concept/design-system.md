# Design system

Design notes for how FLUR looks and feels. Code: `frontend/styles/tokens.css`, `frontend/components/ui/`, catalog at `/dev/ui` (*implemented*). Related: [frontend-architecture](frontend-architecture.md), [ADR-015](../arc42/09-architecture-decisions.md#adr-015--own-design-system-on-tokens).

## Identity

Idea ("Aushang"), principles, colour roles, marks, iconography and voice are in [brand](brand.md). This doc holds the tokens and components that implement them.

## Anti-slop rules (binding)

Things that make interfaces look generic or machine-made. Reviews reject them.

| Don't | Do instead |
|---|---|
| Gradients, gradient text, glows, glassmorphism, background blur | Flat surfaces separated by 1 px borders and spacing |
| Purple/indigo/blue default palettes, a different colour per module | The neutral palette + one accent; category colours only where the user chose them |
| Emoji or sparkle icons in UI text, "✨ AI-style" flourishes | Plain words; icons only where they add meaning |
| Big rounded cards with drop shadows, nested cards | Panels with 10 px radius and a border; shadows only on overlays |
| Hero sections, centred marketing layouts, "Welcome back 👋" | Start with the content: today's information |
| Stock illustrations in empty states | One sentence and one action |
| Badges and pills everywhere | Badges only for status (delayed, overdue, cancelled) |
| Generic copy ("seamless", "supercharge", "Oops!") | Short, concrete language that says what happened and what to do |
| Ad-hoc values (`text-[13px]`, `#3b82f6`, `mt-[7px]`) | Tokens only (lint fails otherwise) |
| Skeleton shimmer on everything, spinners in buttons for 50 ms | Skeletons that match the layout, only after 300 ms |
| Default framework look (stock shadcn slate theme, Inter/Geist) | FLUR tokens and typeface |

## Tokens

All tokens live in `frontend/styles/tokens.css` (Tailwind v4 `@theme`). Components and modules use only these.

### Colour

| Token | Light | Dark | Use |
|---|---|---|---|
| `--color-bg` | `#F4F2ED` | `#141412` | page background (paper) |
| `--color-surface` | `#FBFAF7` | `#1C1B19` | panels, inputs |
| `--color-surface-sunken` | `#ECE9E2` | `#0F0F0E` | tabs track, code editor |
| `--color-border` | `#DCD7CC` | `#2E2C28` | panel and input borders |
| `--color-border-strong` | `#BFB8AA` | `#46433D` | hover, dividers that matter |
| `--color-text` | `#1D1C1A` | `#ECE9E2` | primary text |
| `--color-text-muted` | `#615D55` | `#A6A196` | secondary text |
| `--color-accent` | `#2F6B4F` | `#82C7A3` | primary action, "yours", focus ring |
| `--color-accent-contrast` | `#FFFFFF` | `#0F1A14` | text on accent |
| `--color-accent-soft` | `#E2EDE6` | `#1E2F26` | selected rows, own chore highlight |
| `--color-warning` | `#8F5B00` | `#E6B865` | delays, overdue |
| `--color-danger` | `#B3261E` | `#F2A39B` | errors, cancelled, destructive |

Contrast: text on bg/surface ≥ 7:1 (primary) and ≥ 4.5:1 (muted); verified by a test over the token file.

Category palette (user-selectable in module configs): `slate`, `green`, `teal`, `blue`, `violet`, `rose`, `amber`, `brown` – each with `-fg` and `-bg` tokens in light and dark, muted saturation, all ≥ 4.5:1 for `-fg` on `-bg`.

### Typography

- **Atkinson Hyperlegible Next** (SIL OFL) for all UI text; **Atkinson Hyperlegible Mono** for the YAML editor and IDs. Self-hosted via `next/font/local` (no third-party requests).
- Weights: 400 and 600 only. Numerals: `font-variant-numeric: tabular-nums` for times, dates, counts.

| Token | Size / line height | Use |
|---|---|---|
| `--text-xs` | 12 / 16 | meta, captions |
| `--text-sm` | 14 / 20 | secondary text, table cells |
| `--text-md` | 16 / 24 | body, inputs |
| `--text-lg` | 20 / 28 | panel titles |
| `--text-xl` | 24 / 32 | page titles |
| `--text-2xl` | 32 / 40 | kiosk panel titles, key numbers |
| `--text-display` | 72 / 76 | kiosk clock, tile figure |

The tile figure value is the only text that scales to fit: an inline `font-size` in `em` of `text-display`, down to 50 %, like iOS `minimumScaleFactor` ([tiles](tiles.md)).

### Space, shape, depth, motion

| Token group | Values |
|---|---|
| Space (`--spacing`, base 4 px) | 4, 8, 12, 16, 24, 32, 48, 64 px, used as Tailwind steps 1, 2, 3, 4, 6, 8, 12, 16; controls use `h-control` (44 px on touch devices, 36 px with a mouse, 56 px kiosk), icons `size-icon` (20 px, 24 px kiosk) |
| Radius | `--radius-sm` 6 px (controls), `--radius-md` 10 px (panels, sheets); full only for avatars |
| Border | 1 px everywhere; 2 px focus ring in accent with 2 px offset |
| Shadow | `--shadow-overlay` only for dialog, sheet, popover, toast |
| Motion | `--duration-fast` 120 ms, `--duration-base` 200 ms, `ease-out`; disabled under `prefers-reduced-motion` |
| Icons | lucide, 20 px (24 px kiosk), stroke 1.75 |

## Components (`frontend/components/ui`)

Built on Radix primitives where interaction is non-trivial; styled only with tokens.

| Component | Notes |
|---|---|
| `Button` | variants `primary`, `secondary`, `ghost`, `danger`; one size (`h-control` as minimum, `text-sm`; the kiosk scale raises it); only `primary` is semibold; a long label wraps, a button never sticks out of its row |
| `Stepper` | previous / next through periods (rounds, months): arrow buttons left and right of the title, optional way back to the current one; never text buttons for paging |
| `IconButton` | always with accessible label |
| `FormField` | label, help, error; wraps `Input`, `Textarea`, `Select`, `Checkbox`, `Switch`, `RadioGroup`, `DatePicker`, `TimeInput` |
| `Tabs` | segmented, used for directions, form/YAML; full width below 640 px |
| `Panel` | the widget container: header (title, optional action, collapse) + body; never nested; a bordered card on every width. `useInPanel()` tells children they sit in one. A host that shows the module's name as page title wraps the module in `PanelHostTitle`; a Panel with exactly that title then leaves its heading out (the name appears once) and keeps its action row. `onCollapsedChange` reports user toggles; hosts that do not own the panel (dashboard grid) listen through `PanelCollapseListener` |
| `List`, `ListRow` | rows with leading control, text, trailing meta; row height `h-control`; `href` makes the row a link with a trailing chevron |
| `Badge` | status only: `warning`, `danger`, `neutral`; text and colour only, no icon |
| `Sheet` | read-only detail and navigation (full screen below 640 px, bottom sheet to 899 px, side sheet ≥ 900 px); header and footer fixed |
| `Dialog` | confirmations and every "add" / "create" form (one pattern, no side sheets for forms); destructive confirms name the object; below 640 px full screen with fixed header and footer (safe areas), centred from 640 px. Buttons of a form go into `footer` (`type="submit" form={id}`) |
| `Toast` | short feedback, undo where possible; one flat bar on `surface` with a strong border, so it follows light and dark; undo in accent, a danger icon only for failures; above the tab bar on the phone, bottom right from 900 px |
| `EmptyState`, `ErrorState` | one sentence + one action |
| `Skeleton` | layout-matching, delayed 300 ms |
| `Initials` | resident avatar from initials, neutral colours |
| `DataTable` | admin lists with server pagination; below 640 px every row is an entry: the first column as title, the other columns as label (left, muted) and value (right), columns marked `actions` as a row of buttons at the bottom without label |
| `PageHeader`, `BackLink` | page title + actions, optional `back` link above the title. **Back rule:** navigation destinations (sidebar, tab bar, section strip) have no back link; every page below one has exactly one, pointing to the destination the navigation highlights on it and labelled with that entry's own message key (never `router.back()`), also in its loading, error and not-found states |
| `Sidebar`, `TabBar`, `SectionStrip`, `NavGroups` | the navigation, one look everywhere (see Navigation below) |
| `Tile`, `TileSizeProvider`, `fitLines` | the one home-screen tile renderer: label, key figure, summary, facts, lines, loading and message states; the host sets the size through `TileSizeProvider`, the size picks the detail (figure at `1x1`, the list above) and the measured space the line count and columns; `TileToggle` is the checkbox of a line ([tiles](tiles.md)) |
| `CodeEditor` | Monaco wrapper with FLUR theme for YAML |

Every component exists in the catalog (`/dev/ui`) in light, dark and kiosk scale.

## Navigation

Modelled on the platform conventions people know from their phones and Macs (sidebar on the desktop, tab bar and segment strip on the phone). The model is `navModel` in `frontend/components/shell/nav-items.ts`: every area (a flat, the platform, the flat list) lists only its own pages; other areas are one link each.

| Part | Where | Look |
|---|---|---|
| `Sidebar` | from 900 px, the only navigation there (no top bar) | page background with a hairline to the content; top: flat switcher (in a flat) or wordmark; sections with small muted headings ("Wohnung", "Verwaltung", "Administration"); rows with icon and label, all starting on one 24 px edge; current row: soft accent fill, accent icon, semibold; bottom: the account row |
| top bar | below 900 px | 56 px, surface, hairline: flat switcher left, initials (account sheet) right |
| `TabBar` | below 900 px, fixed bottom | the areas as equal tabs, icon above label: in a flat Übersicht, Profil and Verwaltung for flat admins; outside a flat the flat list and the platform. Current: accent icon and semibold label; no edges, no fills, no "more" tab |
| `SectionStrip` | below 900 px, sticky under the top bar | the pages of the open area (administration, platform) as chips that scroll sideways; current chip filled with the accent. A tapped chip is current at once and stays so until the route arrives. The strip scrolls only when the current chip is not fully visible, and as little as needed (instant on first show and under reduced motion, else smooth); sideways overscroll stays in the strip, and `scroll-padding-top` keeps new pages below the bars; chip width never changes with the state |
| `NavGroups` inset | sheets (flat switcher, account) | grouped rows on a surface card with hairlines between them; chevron for links, a check for the current entry, an arrow for other sites |

The account sheet (initials) holds the flat list, the platform for platform admins, the source code, the operator's imprint and privacy notice (when configured) and sign out.

## Layout

- **Shell:** see Navigation. Every module has a URL (`/t/[slug]/m/[instanceId]`); it is reached from the dashboard, which places every module the flat wants to show. Pages use the full width next to the sidebar (16 px gutter on the phone, 32 px from 900 px); only form fields keep the reading width (`max-w-detail`).
- **Dashboard:** starts with the date line as `h1`; home screen grid of 2 columns below 640 px (width 1 = half, width ≥ 2 = full width), 4 from 640 px; widgets are 1×1 to 4×2 cells ([tiles](tiles.md)) and link to their module page (the kiosk opens them in place).
- **Detail pages:** the host shows the module's name once as `h1` (with a back link to Übersicht) and the module's panel below it without a second heading.
- **Admin pages:** full width; their sections are in the sidebar (≥ 900 px) and in the section strip (phone).
- **Widget anatomy:** title (what), primary content (today/now), at most one primary action. Details go to the module page, not into the widget.

## Kiosk

- Normal type scale (the `data-scale="kiosk"` step up made text too big and clipped content); touch targets keep the touch-device size.
- Only the widgets: no navigation, no wordmark, no flat name on screen (the flat name labels the page for screen readers); the quiet offline notice is the only chrome and appears only while offline.
- Designed for a landscape tablet without scrolling for the default view; overflow scrolls inside panels.
- Home screen is a tile grid like phone widgets: 2 columns narrow, 4 from 900 px, tiles 1×1 to 4×2 cells (`TILE_SIZES`), 16 px gap, fixed row height; its type follows [tiles](tiles.md); apart from line checkboxes (TL17) the whole tile is the touch target and opens the module full screen ([kiosk](kiosk.md#kiosk-home-screen-implemented)).
- No hover-dependent UI, no tooltips, no small text below `--text-md`.
- Dark theme automatically between 22:00 and 06:00 tenant time (configurable in the tenant view settings) to avoid a bright hallway at night (*implemented*, T23: `frontend/components/kiosk/schedule.ts`, see [kiosk](kiosk.md#kiosk-dashboard-implemented-t23)).
- "Yours" does not exist on the kiosk (no personal identity); the accent marks actionable items instead.

## Writing

Voice and wording rules: [brand › Voice](brand.md#voice). All text via message catalogs ([i18n](frontend-architecture.md#i18n)).

## States

Every data-bound view defines four states: loading (skeleton), empty (one sentence + action), error (what + retry), stale/offline (last data + quiet indicator). Optimistic updates roll back with a toast.

## Accessibility

WCAG 2.2 AA: keyboard reachable, visible focus, labels for all controls, contrast as above, reduced motion respected, no information by colour alone (a text label accompanies status colours). Checked by contrast tests and review; no automated a11y scan in the MVP. Deliberate deviation: the viewport sets `maximum-scale=1` and `user-scalable=no`, so phones do not zoom on focus or pinch (app-like behaviour); text resizing through the browser or system settings keeps working.

## Brand

Wordmark and monogram: [brand › Name and marks](brand.md#name-and-marks).

## Governance

1. **DS1** Tokens are the only source of colours, sizes, spacing, radii and shadows. A lint script rejects arbitrary Tailwind values and hex colours outside `tokens.css`.
2. **DS2** Modules use `components/ui` only; new shared components are added to the catalog with tests before use.
3. **DS3** Contrast and component tests (Vitest) cover tokens and `components/ui`.
4. **DS4** Design review checklist for UI pull requests: anti-slop table, four states, kiosk + 360 px checked, texts in catalogs, a11y checked.

## Implementation notes

- Dark values are declared twice in `tokens.css` (explicit `[data-theme="dark"]` and `prefers-color-scheme` unless `data-theme="light"`); a test keeps both identical.
- Tailwind defaults are reset (`--color-*: initial`, ...): only FLUR tokens generate utilities. Radix state attributes are exposed as named variants (`state-open`, `state-checked`, `state-active`, ...), `aria-current="page"` as `current-page`, so components need no arbitrary `data-[...]` values.
- Breakpoints: `sm` 640, `md` 900, `lg` 1280 px. Content widths: `max-w-content` 1440, `max-w-detail` 880 px.
- `Button` `danger` is an outlined variant (danger colour text and border) because the token set has no on-danger colour. Radio buttons and switches are the only round controls besides avatars.
- Inputs use `border-strong` for their outline. Current navigation entries never rely on colour alone: a fill plus weight (sidebar), weight (tab bar), a filled chip against outlined ones (strip), a check (inset lists).
- `Skeleton` keeps its space but stays invisible for 300 ms. `DataTable` never sorts or filters rows; it reports sort and page changes to the server-backed caller.
- Built-in labels (close, retry, pagination) come from `messages/de/ui.json` (area `ui`); callers pass domain texts as props.
- Tests: contrast (`styles/tokens.test.ts`), component tests (`components/ui/ui.test.tsx`), design lint (`scripts/lint-design.test.ts`).

![Light](assets/design-system-catalog-light.png)
![Dark](assets/design-system-catalog-dark.png)
![Kiosk](assets/design-system-catalog-kiosk.png)

## Source map (*implemented*)

| Topic | Path |
|---|---|
| Tokens | `frontend/styles/tokens.css` |
| Fonts | `frontend/styles/fonts/` |
| Components | `frontend/components/ui/` |
| Catalog | `frontend/app/dev/ui/` |
| Token lint | `frontend/scripts/lint-design.ts` |
| Fonts (loader) | `frontend/styles/fonts.ts` |
| Base CSS | `frontend/styles/base.css` |
| Contrast test | `frontend/styles/contrast.ts`, `frontend/styles/tokens.test.ts` |
| Messages | `frontend/messages/de/ui.json` |
