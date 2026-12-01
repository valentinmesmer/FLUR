# Contributing to FLUR

Contributions are welcome – bug reports, ideas, translations, new modules.

## Before you start

- Discuss larger changes (new module, new core hook, architectural change) in an issue first.
- New modules follow the [module development guide](support/docs/concept/module-development.md).
- Architectural decisions are recorded as ADRs in [`09-architecture-decisions.md`](support/docs/arc42/09-architecture-decisions.md).

## Conventions

- Everything in English: code, identifiers, commits ([Conventional Commits](https://www.conventionalcommits.org/)), documentation.
- User-facing text only via message catalogs ([i18n](support/docs/concept/frontend-architecture.md#i18n)).
- New source files carry the header `SPDX-License-Identifier: MIT`.
- By contributing you agree that your work is licensed under MIT, without additional terms (Developer Certificate of Origin, `git commit -s`).
- UI changes follow the [design system](support/docs/concept/design-system.md).

## Checks before a merge

```bash
cd backend && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test --workspace
cd frontend && bun run lint && bun run test && bun run build
bun support/scripts/check-doc-paths.ts   # repo paths and Markdown links in the docs
```

Every change ships its tests and updates affected docs under `support/docs/` in the same pull request ([testing strategy](support/docs/concept/testing.md)).

## Branches and releases

- Default branch is `development`; it produces prereleases `vX.Y.Z-dev.N`.
- Stable releases are created only on `main` via merge commit from `development`.
- Details: [ADR-014](support/docs/arc42/09-architecture-decisions.md#adr-014--release-model-github-semantic-release-immutable-images).
