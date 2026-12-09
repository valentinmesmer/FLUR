# Widget tiles – detail per size

Design notes for what a home-screen widget shows in each size. Code: `frontend/components/ui/tile.tsx` (the one tile renderer, `tileDetail`, `fitLines`), `frontend/components/ui/tile-sizes.ts` (the sizes), `frontend/module-sdk/types.ts` (`TileProps`, `sizes`, `Tile` in `defineModule`). Related: [views](views.md) (grid, editor), [kiosk](kiosk.md#kiosk-home-screen-implemented) (home screen), [design system](design-system.md), [module development](module-development.md#tiles).

**Boundary.** A module describes *what* its tile knows (one key fact, a short summary, a list of lines); the UI kit decides *how* it is shown in each size. Modules never branch on the size, so every module grows and shrinks the same way. A tap on a tile opens the module's `Widget`; the only control a tile may hold is a line's checkbox (TL17).

Best practice it follows: phone widgets (the small size is one glanceable number; larger sizes are a list under a header that carries the count; the hero number shrinks to fit, like `minimumScaleFactor`) and responsive lists (the size picks the content, the available space picks how many rows and columns).

## Mental model

```
module ──► content { label, figure, summary, lines? (or facts) }   (data, no size)
size   ──► tileDetail { glance, secondary, grouped, maxColumns }   (what is shown)
space  ──► rows that fit, columns that fit, figure scale            (how much)
```

1. **The size picks the detail**: `1x1` is the figure; every larger size is the list, with more parts per line, groups and columns as the size grows.
2. **The space picks the amount**: how many lines and columns fit is measured, never guessed per size.

## Core entities

### Tile content (`Tile` props, module-provided)

| Field | Meaning | Example (shopping list) |
|---|---|---|
| `label` | muted top line, the instance name | "Einkauf" |
| `figure` | the key fact for `1x1`: `value` (digits only: a count, a time, a percentage), optional `unit`, `caption`, `lead` (e.g. a line badge), `tone` (`default`, `accent` for live data, `muted` for less certain values, `warning`, `danger`) | `7`, caption "Artikel zu kaufen" |
| `summary` | the key fact in a few words, right in the header of every size above `1x1` | "7 Artikel" |
| `lines` | the list: `key`, `primary`, optional `lead`, `secondary`, `trailing`, `struck`, `group` | "Milch" · "1 l" |
| `scenes` | optional own layout per shape instead of the list (TL18): `row` (`2x1`–`4x1`), `column` (`1x2`), `block` (`2x2`–`4x2`); `1x1` always shows the figure | weather: now + hourly strip |
| `groupFill` | how groups share the rows: `share` (default, equally) or `order` (time-ordered groups, earlier first; TL12, TL13) | Heute, Morgen, Demnächst |
| `facts` | figure-only tiles (no `lines`): up to two short muted lines beside or below the figure | "KW 46" |
| `loading` | skeleton instead of the content | |
| `message` | one muted sentence instead of the content: empty or unreachable | "Nichts zu kaufen." |

A line is one text row; every part truncates. `lead` is short and fixed (badge, day), `toggle` a `TileToggle` in its place (TL17), `primary` the name, `secondary` muted context after it, `trailing` a right-aligned status or time. The leads of a column line up (TL16).

### Detail per size (`tileDetail`)

| Size | Shows | Line parts | Groups | Columns (at most) |
|---|---|---|---|---|
| `1x1` | label, figure | – | – | – |
| `2x1` | label + summary, list | all | no | 1 |
| `3x1`, `4x1` | label + summary, list | all | no | 2, 3 |
| `1x2` | label + summary, list | `lead`, `primary`, `trailing` | no | 1 |
| `2x2` | label + summary, list | all | yes | 1 |
| `3x2`, `4x2` | label + summary, list | all | yes | 2, 3 |

### Size classes

Each size answers one question; the time horizon grows with the size.

| Class | Sizes | Question | Shows |
|---|---|---|---|
| S | `1x1` | "Is there something now?" | one figure and its caption |
| M | `2x1`, `3x1`, `4x1`, `1x2` | "What is today?" | summary in the header; with `order` only the first group (today) |
| L | `2x2`, `3x2`, `4x2` | "Today, then what comes next?" | groups in time order; later groups only with rows left over |

Figure-only tiles show the figure in every size: alone at `1x1`, with `facts` at the right edge one cell high, with `facts` below it two cells high (vertically centred).

## Rules

1. **TL1** A module implements one `Tile` component and lists its `sizes`; the component returns the UI kit's `Tile` with content and never reads the size. The size reaches the renderer through `TileSizeProvider`, set by the host.
2. **TL2** `figure.value` is digits only (a count, a time, a percentage, "0" for "now"); words go to `unit` or `caption`. It is set in `text-display` and shrinks to fit the width, down to half (`MIN_FIGURE_SCALE`), never wraps.
3. **TL3** The size decides what is shown, as in the table above (`tileDetail`); space never adds detail.
4. **TL4** Every tile with data has a `figure`; every tile with `lines` also has a `summary` (it may be omitted only where the first line already is the key fact, e.g. the next departure). There is no "+N weitere" line.
5. **TL5** Line count and columns are measured: as many rows as fit the list region (the tallest row sets the row height; headings count as rows), as many columns as are at least 22 rem wide (`COLUMN_REM`), up to the size's limit. Columns fill top to bottom, left first. Lines without groups that all fit are spread evenly over the columns (7 lines in 3 columns: 3, 3, 1); a column left empty takes no width, so the filled ones share the whole tile. Without layout (server render, tests) the list shows 3 rows one cell high and 8 rows two cells high, in one column.
6. **TL6** Groups (`line.group`, a short heading such as "Bus" or "Richtung Hbf") are shown only in two-high sizes from two cells wide. Lines are regrouped by group in order of first appearance (each group keeps its order) under a heading; with several columns the groups are dealt to the columns in turn. When not all lines fit, a column's rows are shared equally between its groups (every group at least one line, unused share goes to the others); a group that cannot show one line is left out. In other sizes `group` is ignored and the lines keep their order.
7. **TL7** `message` and `loading` replace the content in every size; the label stays.
8. **TL8** A module offers a size only if it adds detail or legibility over the next smaller one (a module need not offer every size). A stored size the module does not offer falls back to the smallest it offers ([views](views.md)).
9. **TL9** Type: label `text-sm` semibold muted; summary `text-sm` muted, right in the header; figure value `text-display` semibold tabular (scaled to fit), unit `text-2xl`, caption and facts `text-md` muted; lines: primary and trailing (semibold tabular) `text-md` below `sm`, `text-lg` from `sm`; lead and secondary `text-sm` muted below `sm`, `text-md` from `sm`; group heading `text-sm` semibold muted with a hairline above it (except the first heading of a column) and the line height of a line (`leading-6`, `leading-7` from `sm`), so headings and lines are equally high and the measured row count matches what is drawn. The kiosk token scale raises every step, so the kiosk keeps the larger type. Rows are measured, so the smaller phone type simply fits more of them. Tones use `text-accent` / `text-text-muted` / `text-warning` / `text-danger` and always come with words, form or a screen-reader text (no information by colour alone).

- **TL12** `groupFill="order"` in grouped sizes (two high, from two wide): groups are laid out in order of first appearance, top to bottom; a later group gets only the rows the earlier ones leave and is left out when heading and one line do not fit. With several columns the groups flow column after column: a group that does not fully fit the rest of a column moves to the next column, in the last column (or in an empty one) it is cut. Rows are not shared equally (unlike TL6).
- **TL13** `groupFill="order"` in ungrouped sizes (one high, and `1x2`): only the lines of the first group are shown, without heading, in the usual columns.
- **TL14** A time-based module whose first horizon (today) is empty says so in `summary` and starts its groups with the next one that has entries, each line carrying its day as `lead` ("morgen", "Mi., 25.11."), so no later entry looks like today's. `message` stays for "nothing at all" and "unreachable" (TL7).
- **TL15** A line whose `lead` only repeats its group heading is marked `leadIsGroup` by the module ("morgen" under "Morgen"); the lead is hidden in grouped sizes and stays in ungrouped ones, so the day stays visible (`leadRepeatsGroup`). No text comparison: it works in every language.
- **TL16** A list column is one grid of three columns: lead, name, trailing. Every row sits on it (`subgrid`), so the leads of a column share the width of the widest one and the names start flush ("Sa., 5.12." and "Di., 8.12."), without fixed widths. A row without a visible lead starts its name at the left edge, one without trailing runs it to the right edge; headings span the column.
- **TL17** A line may carry one `toggle` (`TileToggle`: a checkbox with an enlarged touch area) to finish something without opening the module; it takes the place of the `lead`. It is for ticking only: no buttons, links or inputs. `warning` gives an unticked box a thicker warning border (something is late; the module also says it in the label and in a short `trailing`). In a one-cell-wide list with toggles (`1x2`) names wrap to up to three lines in the small type and `trailing` is not shown. The host lays the opening button or link *under* the tile content, which lets every other tap through, so controls are never nested; the view editor's preview is `inert`. The module shows the change at once (optimistic, rollback toast); the ticked line leaves the tile, the module's widget keeps it for taking back. `1x1` shows no lines and therefore no toggle. The calendar is the reference ([module-calendar](module-calendar.md#widget-and-tile)).

- **TL18** `scenes` is for content that is no list (a weather forecast, after Apple's widgets). The kit picks the scene by the size's *shape* (`tileSceneShape`: one high is a `row`, one wide and two high a `column`, everything else above `1x1` a `block`), so the module still never reads the size (TL1). A shape without a scene falls back to the list (or the figure-only layout); `1x1` always shows the figure (TL2). The kit does not measure a scene: it sits in the body clipped (`overflow-hidden`) and the module makes it clip cleanly, e.g. a wrapping strip of fixed-height columns of which only the first row is visible. With a scene the header shows no `summary`. `message` and `loading` still win (TL7). Reference: [module-weather](module-weather.md#widget).

## Golden test cases

`frontend/components/ui/ui.test.tsx` (renderer) and `frontend/components/ui/tile.test.ts` (pure `tileDetail`, `fitLines`):

| # | Given | Expected |
|---|---|---|
| TLG1 | `1x1`, figure 7, summary, 12 lines | label and figure, no summary, no line |
| TLG2 | `2x1`, summary "7 Artikel", 12 lines, no layout | summary in the header, no figure, 3 lines |
| TLG3 | `4x2`, 30 lines, no layout | no figure, 8 lines |
| TLG4 | `1x2`, lines with `secondary` | secondary not rendered |
| TLG5 | `tileDetail` for all sizes | the table above |
| TLG6 | `fitLines`: 10 flat lines, room for 4 per column, 2 columns | columns of 4 and 4 |
| TLG7 | `fitLines`: groups A (6 lines), B (1 line), room for 6 rows, 1 column | A heading + 3 lines, B heading + 1 line |
| TLG8 | `fitLines`: groups A, B, C, 2 columns | A and C left, B right |
| TLG9 | `fitLines`: 3 groups, room for 3 rows, 1 column | A heading + 2 lines; B and C left out |
| TLG10 | `2x1` with groups | no headings, original order |
| TLG11 | `message` set | message sentence, no figure, no lines |
| TLG12 | figure-only, `1x1` and `2x1` | figure alone; figure with facts |
| TLG13 | `fitLines` order: groups Heute (5) and Morgen (3), room for 6 rows, 1 column | Heute heading + 5 lines; Morgen left out |
| TLG14 | same, room for 8 rows | Heute heading + 5 lines, Morgen heading + 1 line |
| TLG15 | `2x1` with `order`, groups Heute and Morgen | only Heute's lines, no headings |
| TLG16 | calendar tile, nothing today, one entry later | message "Heute steht nichts an.", no line |
| TLG17 | `leadRepeatsGroup`: lead "morgen", group "Morgen", grouped and ungrouped | hidden grouped, shown ungrouped |
| TLG18 | rows with and without lead and trailing | with lead: name in the second column; without: name from the first; without trailing: name to the last |
| TLG20 | `tileSceneShape` for all sizes | `1x1` none; `2x1`–`4x1` row; `1x2` column; `2x2`–`4x2` block |
| TLG21 | scenes `row` and `block`; sizes `2x1`, `2x2`, `1x2`, `1x1` | row scene, block scene, list (no `column` scene), figure; no summary with a scene |
| TLG19 | line with `toggle` and `lead` | the checkbox ticks, the lead is not shown |

## Source map

| Topic | Path |
|---|---|
| Sizes (*implemented*) | `frontend/components/ui/tile-sizes.ts` |
| Renderer, detail per size, size context, line fitting (*implemented*) | `frontend/components/ui/tile.tsx` |
| SDK contract `sizes`, `Tile`, `TileProps` (*implemented*) | `frontend/module-sdk/{types,define}.ts` |
| Host: size provider, fallback tile (*implemented*) | `frontend/components/view/HomeScreen.tsx`, `frontend/components/kiosk/DefaultTile.tsx` |
| Module tile content (*implemented*) | `frontend/modules/<type>/Tile.tsx` |
| Catalog entry (*implemented*) | `frontend/app/dev/ui/catalog.tsx` |
