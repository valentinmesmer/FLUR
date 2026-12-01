# FLUR frontend

Next.js (App Router, TypeScript strict) UI and BFF. See `support/docs/concept/frontend-architecture.md`.

```bash
bun install
bun run dev          # http://localhost:3000, health check at /healthz
bun run lint         # Biome + i18n lint + design lint
bun run test         # Vitest
bun run build
```

## Design system

- Tokens: `styles/tokens.css`; components: `import { ... } from "@/components/ui"`; catalog: `/dev/ui` (development, or `FLUR_DEV_UI=1`).
- `bun run lint:design` rejects arbitrary Tailwind values, colours and `box-shadow` outside `styles/`, gradients, and Radix imports outside `components/ui`.

## i18n

- Texts only via catalogs: `messages/<locale>/<area>.json`, modules `modules/<type>/messages/<locale>.json`.
- `FLUR_LOCALES` (comma-separated, default `de`) lists the enabled locales; the first is the fallback.
- `bun run lint:i18n` fails on hard-coded JSX text and on `aria-label`/`title`/`placeholder` literals, and reports keys missing in other enabled locales.
- Dates, times and numbers via `useFormat()` (`lib/format.ts`), which uses the tenant time zone when the intl provider has one.
