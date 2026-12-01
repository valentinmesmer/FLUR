// SPDX-License-Identifier: MIT
import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useIdleReset } from "./use-idle-reset";

beforeEach(() => vi.useFakeTimers());
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("useIdleReset (K7)", () => {
  it("fires once after the idle time, touch restarts the countdown", () => {
    const onIdle = vi.fn();
    renderHook(() => useIdleReset(true, onIdle, 1000));
    act(() => vi.advanceTimersByTime(900));
    act(() => {
      window.dispatchEvent(new Event("pointerdown"));
    });
    act(() => vi.advanceTimersByTime(900));
    expect(onIdle).not.toHaveBeenCalled();
    act(() => vi.advanceTimersByTime(200));
    expect(onIdle).toHaveBeenCalledTimes(1);
  });

  it("does nothing while inactive", () => {
    const onIdle = vi.fn();
    renderHook(() => useIdleReset(false, onIdle, 1000));
    act(() => vi.advanceTimersByTime(5000));
    expect(onIdle).not.toHaveBeenCalled();
  });
});
