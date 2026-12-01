// SPDX-License-Identifier: MIT
import { QueryClient } from "@tanstack/react-query";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { type EventSourceLike, startRealtime } from "./client";
import { invalidationKeys } from "./events";

class FakeSource implements EventSourceLike {
  static all: FakeSource[] = [];
  readyState = 0;
  onopen: ((event: Event) => void) | null = null;
  onerror: ((event: Event) => void) | null = null;
  closed = false;
  private listeners = new Map<string, (event: MessageEvent<string>) => void>();
  constructor(readonly url: string) {
    FakeSource.all.push(this);
  }
  addEventListener(type: string, listener: (event: MessageEvent<string>) => void) {
    this.listeners.set(type, listener);
  }
  close() {
    this.closed = true;
    this.readyState = 2;
  }
  open() {
    this.readyState = 1;
    this.onopen?.(new Event("open"));
  }
  emit(type: string, data: unknown) {
    this.listeners.get(type)?.({ data: JSON.stringify(data) } as MessageEvent<string>);
  }
  fail() {
    this.readyState = 2;
    this.onerror?.(new Event("error"));
  }
}

beforeEach(() => {
  vi.useFakeTimers();
  FakeSource.all = [];
});
afterEach(() => vi.useRealTimers());

function setup(extra: Partial<Parameters<typeof startRealtime>[0]> = {}) {
  const queryClient = new QueryClient();
  const invalidate = vi.spyOn(queryClient, "invalidateQueries");
  const stop = startRealtime({
    tenantId: "t1",
    queryClient,
    createEventSource: (url) => new FakeSource(url),
    random: () => 1,
    ...extra,
  });
  return {
    invalidate,
    stop,
    source: () => FakeSource.all[FakeSource.all.length - 1] as FakeSource,
  };
}

describe("realtime client", () => {
  it("connects to the tenant stream through the BFF", () => {
    expect(setup().source().url).toBe("/api/backend/v1/tenants/t1/events");
  });

  it("maps events to query keys (RTT1 client side)", () => {
    expect(invalidationKeys("t1", "instance.data_changed", { instance_id: "i1" })).toEqual([
      ["t1", "instance", "i1"],
    ]);
    expect(invalidationKeys("t1", "instance.data_changed", {})).toEqual([["t1", "instance"]]);
    expect(invalidationKeys("t1", "view.changed", { scope: "tenant" })).toEqual([["t1", "views"]]);
    expect(invalidationKeys("t1", "session.revoked", {})).toEqual([]);
  });

  it("debounces and de-duplicates invalidations", () => {
    const { invalidate, source } = setup();
    source().open();
    source().emit("instance.data_changed", { instance_id: "i1" });
    source().emit("instance.data_changed", { instance_id: "i1" });
    source().emit("instance.data_changed", { instance_id: "i2" });
    expect(invalidate).not.toHaveBeenCalled();
    vi.advanceTimersByTime(150);
    expect(invalidate).toHaveBeenCalledTimes(2);
  });

  it("reports session.revoked", () => {
    const onSessionRevoked = vi.fn();
    const { source } = setup({ onSessionRevoked });
    source().emit("session.revoked", {});
    expect(onSessionRevoked).toHaveBeenCalled();
  });

  it("reconnects with a growing, jittered delay and re-fetches the tenant after a gap", () => {
    const { invalidate, source } = setup({ random: () => 0 });
    source().open();
    source().fail();
    expect(FakeSource.all).toHaveLength(1);
    vi.advanceTimersByTime(500); // 1000 ms * (0.5 + 0)
    expect(FakeSource.all).toHaveLength(2);
    source().fail();
    vi.advanceTimersByTime(999); // second attempt: 2000 ms * 0.5
    expect(FakeSource.all).toHaveLength(2);
    vi.advanceTimersByTime(1);
    expect(FakeSource.all).toHaveLength(3);
    source().open();
    vi.advanceTimersByTime(150);
    expect(invalidate).toHaveBeenCalledWith({ queryKey: ["t1"] });
  });

  it("does not interfere while the browser retries itself", () => {
    const { source } = setup();
    const current = source();
    current.readyState = 0;
    current.onerror?.(new Event("error"));
    vi.advanceTimersByTime(60_000);
    expect(FakeSource.all).toHaveLength(1);
  });

  it("stops cleanly", () => {
    const { stop, source, invalidate } = setup();
    const current = source();
    current.emit("view.changed", {});
    stop();
    vi.advanceTimersByTime(60_000);
    expect(current.closed).toBe(true);
    expect(invalidate).not.toHaveBeenCalled();
    expect(FakeSource.all).toHaveLength(1);
  });
});
