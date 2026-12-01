# Brand

Design notes for FLUR's identity: what the product is like, how it looks and how it speaks. The tokens and components that implement it are in the [design system](design-system.md); what widgets show per size is in [tiles](tiles.md). Code: `frontend/styles/tokens.css`, `frontend/components/ui/brand.tsx` (wordmark, monogram).

**Boundary.** This doc fixes the identity (idea, names, roles, voice, rules). Concrete values live in `tokens.css` only; this doc refers to them by token name.

## Idea

FLUR is the **Aushang**: the notice in the hallway of a shared flat. A good notice is printed on plain paper, set in clear type, dated, and says what to do. You read it in passing, at 7 a.m., from a few steps away. FLUR should feel the same: calm, useful, a little analogue, never loud.

| FLUR is | FLUR is not |
|---|---|
| a notice board: dated, factual, readable in passing | a feed, a game, a productivity app |
| shared: it belongs to the flat, not to one person | a personal assistant that "helps you" |
| quiet: one colour, one typeface, hairlines | decorated: gradients, glows, mascots, confetti |
| direct: "Müll rausbringen, heute" | chatty: "Hey! Don't forget to take out the trash 🗑️" |

## Mental model

```
Idea (Aushang) ─► Principles (5) ─► Roles (colour, type, shape, voice) ─► Tokens (tokens.css) ─► Components
```

Every visual decision can be traced back up this chain. If a detail cannot name its role, it does not belong in the UI.

## Principles

1. **Today first.** Every screen starts with what matters now; the date leads the home screen. Later things follow, smaller.
2. **Ink on paper.** Neutral surfaces, dark text, separation by hairlines and space. Depth (shadow) only for things that float above the page (overlays).
3. **One signal colour.** Green means "do this / yours / live". Amber and red mean "late" and "wrong". Everything else is ink.
4. **Same part, same job.** A list row is a list row in every module; a module never brings its own look.
5. **Readable in passing.** Big tabular numbers, short lines, no text below 12 px on the phone, none below 16 px on the kiosk.

## Name and marks

| Element | Rule |
|---|---|
| Name | "FLUR", always in capitals as the wordmark; in running text "FLUR" as well. Never "Flur App", never with a slogan. |
| Wordmark | `Wordmark` component: FLUR in Atkinson Hyperlegible Next 600, tracking `--tracking-wordmark` (0.08 em), colour `text`. Used at the top of the sidebar outside a flat, in the phone top bar outside a flat, on sign-in and kiosk pairing. Inside a flat the flat name takes its place (sidebar top, phone top bar); the kiosk shows no wordmark, only the widgets. |
| Monogram | One vector source, `frontend/lib/brand/mark.ts`: an "F" (40 × 56 on a 100 grid, stem 14, bars 13, shifted 2 right for optical balance) in `accent-contrast` on an `accent` square. Rounded (`--radius-sm` relative to 32 px) for the favicon, the `Monogram` component and "any" app icons; full bleed where the system cuts the shape (Apple touch icon, maskable Android icon). The "F" stays inside the maskable safe circle, so every variant is the same drawing. Used for favicon, app icons and where the app itself is meant (the install hint); never as decoration inside pages. |
| Clear space | Around the wordmark at least the height of the "F". |
| Don't | outline, shadow, gradient, rotate, recolour per module, place on a photo, animate. |

## Colour roles

Values: `tokens.css`. Names are for talking about colour; code uses the token.

| Name | Token | Role |
|---|---|---|
| Papier | `bg` | page background |
| Blatt | `surface` | tiles, panels, bars, inputs |
| Tiefe | `surface-sunken` | tracks, pressed state, code |
| Linie | `border`, `border-strong` | hairlines; `border-strong` for inputs and dividers that matter |
| Tinte | `text`, `text-muted` | all text; muted for meta and labels |
| Flurgrün | `accent`, `accent-soft`, `accent-contrast` | primary action, current navigation entry, "yours", live data, focus ring |
| Bernstein | `warning` | late, overdue, delayed |
| Ziegel | `danger` | errors, cancelled, destructive |
| Kategorien | `category-*` | only where the user chose a colour (calendar categories, line colours) |

Rules:

- **BR1** At most one Flurgrün element that asks for action per view region (one primary button per dialog, one current tab).
- **BR2** Status colours never stand alone: a word, a form (edge, strike-through) or screen-reader text goes with them.
- **BR3** No module has its own colour. Module identity comes from its name and icon, not from colour.
- **BR4** Dark mode is the same palette at night, not a different brand: same roles, same contrast rules.

## Typography

- One family: **Atkinson Hyperlegible Next** (UI), **Atkinson Hyperlegible Mono** (IDs, YAML). Chosen for legibility at a distance and for low vision, which is the brand promise "readable in passing".
- Two weights: 400 and 600. No italics in UI, no all-caps labels (except the wordmark).
- Numbers that change (times, counts, money) are tabular.
- Hierarchy on the phone: date line `text-xl` 600 → section/tile label `text-sm` 600 muted → content `text-md`/`text-lg` → meta `text-sm` muted.

## Shape and depth

- Radius: `--radius-sm` for controls, `--radius-md` for tiles, panels and sheets; round only for avatars, radio buttons and switches.
- Borders: 1 px hairlines. The current place is shown by a soft accent fill, an accent icon and weight (sidebar, tab bar) or a filled chip; never with a glow or a thick coloured bar.
- Shadow: `--shadow-overlay` only on dialogs, sheets, popovers, toasts. Tiles and panels lie flat on the paper.

## Iconography

- lucide, stroke 1.75, `size-icon` (20 px, 24 px kiosk), colour = text colour of its context.
- Icons where they carry meaning: navigation tabs, the kind of a calendar entry, row actions (pencil, trash), status (warning triangle in an error message).
- No icon next to every heading, no icon-only buttons without an accessible label, no filled or duotone icon sets, no emoji.

## Layout signature

What makes a FLUR screen recognisable at a glance:

1. **Date line** at the top of the home screen ("Montag, 30. November").
2. **Flat tiles on paper**: `surface` tiles with a hairline on `bg`, 12–16 px gaps, no shadows.
3. **Big tabular figures** in tiles, set in `text-display`, shrinking to fit.
4. **Thumb zone**: navigation and primary actions at the bottom on the phone (tab bar, sheet footers); sub-pages as a chip strip right under the top bar.
5. **Left-aligned everything**: no centred hero layouts; empty states are one left-aligned sentence and one button.

## Voice

German first, informal "du", sentence case, no exclamation marks, no emoji.

| Situation | Write | Don't write |
|---|---|---|
| Empty | "Heute steht nichts an." | "Alles erledigt! 🎉 Genieß deinen Tag!" |
| Error | "Die Abfahrten konnten nicht geladen werden. Prüfe die Verbindung und versuche es noch einmal." | "Oops! Etwas ist schiefgelaufen." |
| Button | "Abhaken", "Speichern", "Einladen" | "OK", "Los geht's", "Jetzt starten" |
| Destructive | "Raum ‚Küche' löschen" | "Bist du sicher?" |
| Time | "heute", "morgen", "seit 3 Tagen überfällig" | "in Kürze", "bald" |

## Anti-slop rules (binding)

The table in [design system › Anti-slop rules](design-system.md#anti-slop-rules-binding) is binding for every UI change. In addition:

- **BR5** No marketing patterns inside the app: no hero, no feature grid, no "Welcome back", no onboarding carousel.
- **BR6** No AI flourishes: no sparkles, no "smart" labels, no typing animations, no gradient borders.
- **BR7** No decorative motion: motion only shows where something came from (sheet slides up, dialog fades in), 120–200 ms, off under reduced motion.
- **BR8** Copy is written for this screen, not generic: it names the thing ("Einkaufsliste"), the person ("Anna") and the time ("heute").

## Source map

| Topic | Path |
|---|---|
| Tokens (*implemented*) | `frontend/styles/tokens.css` |
| Wordmark, monogram (*implemented*) | `frontend/components/ui/brand.tsx` |
| Fonts (*implemented*) | `frontend/styles/fonts/`, `frontend/styles/fonts.ts` |
| Messages (voice) (*implemented*) | `frontend/messages/de/` |

Related: [design system](design-system.md), [tiles](tiles.md), [frontend architecture](frontend-architecture.md).
