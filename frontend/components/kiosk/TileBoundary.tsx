// SPDX-License-Identifier: MIT
"use client";

import { Component, type ReactNode } from "react";

/**
 * One failing tile must not take the home screen down. Its fallback is the generic tile; there is
 * no retry button because a tile is itself a button.
 */
export class TileBoundary extends Component<
  { fallback: ReactNode; children: ReactNode },
  { failed: boolean }
> {
  state = { failed: false };

  static getDerivedStateFromError() {
    return { failed: true };
  }

  componentDidCatch(error: unknown) {
    console.error("Tile failed", error);
  }

  render() {
    return this.state.failed ? this.props.fallback : this.props.children;
  }
}
