// SPDX-License-Identifier: MIT
// No "use client": the server (module registry) reads these values, which a client module cannot give it.

/**
 * The sizes of a home-screen tile, named `<width>x<height>` in grid cells; the one place that lists
 * them (the API `Size`, the grid and the size picker follow). What a size shows is `tileDetail`
 * (`tile.tsx`). To add a size: one line here, one `Size` variant in
 * `backend/crates/core/src/views/domain.rs`, the table in `tiles.md`.
 */
export const TILE_SIZES = {
  "1x1": { w: 1, h: 1 },
  "2x1": { w: 2, h: 1 },
  "3x1": { w: 3, h: 1 },
  "4x1": { w: 4, h: 1 },
  "1x2": { w: 1, h: 2 },
  "2x2": { w: 2, h: 2 },
  "3x2": { w: 3, h: 2 },
  "4x2": { w: 4, h: 2 },
} as const satisfies Record<string, { w: number; h: number }>;

/** The API `Size`: the SDK `TileSize` must stay assignable to it, so TypeScript flags a new API size. */
export type TileSize = keyof typeof TILE_SIZES;

/** All sizes, smallest first (the order of `TILE_SIZES`). */
export const TILE_SIZE_ORDER = Object.keys(TILE_SIZES) as TileSize[];
