// SPDX-License-Identifier: MIT
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, renderHook, waitFor } from "@testing-library/react";
import { NextIntlClientProvider } from "next-intl";
import { type ReactNode, useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { type ActorKind, ModuleHost, useActor, useResidents } from "..";

beforeEach(() => vi.useFakeTimers({ toFake: ["Date"], now: new Date("2026-11-13T10:00:00Z") }));
afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

function Shell({ actorKind, children }: { actorKind: ActorKind; children: ReactNode }) {
  const [client] = useState(
    () => new QueryClient({ defaultOptions: { queries: { retry: false } } }),
  );
  return (
    <NextIntlClientProvider locale="de" messages={{}}>
      <QueryClientProvider client={client}>
        <ModuleHost tenantId="t1" actorKind={actorKind} timeZone="Europe/Berlin" moduleType="demo">
          {children}
        </ModuleHost>
      </QueryClientProvider>
    </NextIntlClientProvider>
  );
}

function wrapper({ children }: { children: ReactNode }) {
  return <Shell actorKind="user">{children}</Shell>;
}

function kioskWrapper({ children }: { children: ReactNode }) {
  return <Shell actorKind="kiosk">{children}</Shell>;
}

const RESIDENTS = [
  { id: "r1", display_name: "Anna Muster", nickname: "Anni" },
  { id: "r2", display_name: "Ben", nickname: null },
];

function me(role: string, residentId: string | null, globalAdmin = false) {
  return {
    user: {},
    global_admin: globalAdmin,
    memberships: [
      { tenant_id: "t1", slug: "zwei", name: "WG", role, resident_id: residentId },
      { tenant_id: "t2", slug: "x", name: "Other", role: "tenant_admin", resident_id: "zz" },
    ],
  };
}

function stub(meAnswer: unknown) {
  const urls: string[] = [];
  vi.stubGlobal(
    "fetch",
    vi.fn(async (url: string) => {
      urls.push(url);
      if (url === "/api/backend/v1/me") {
        return meAnswer instanceof Response ? meAnswer : Response.json(meAnswer);
      }
      if (url.includes("/residents")) return Response.json(RESIDENTS);
      return new Response(null, { status: 404 });
    }),
  );
  return urls;
}

describe("useResidents", () => {
  it("lists the residents living there today with initials", async () => {
    const urls = stub(me("member", null));
    const { result } = renderHook(() => useResidents(), { wrapper });
    await waitFor(() => expect(result.current.data).toBeDefined());
    expect(urls[0]).toBe("/api/backend/v1/tenants/t1/residents?active_on=2026-11-13");
    expect(result.current.data).toEqual([
      { id: "r1", displayName: "Anna Muster", nickname: "Anni", initials: "AM" },
      { id: "r2", displayName: "Ben", nickname: null, initials: "B" },
    ]);
  });
});

describe("useActor", () => {
  it("a user is their linked resident of this flat (other flats are ignored)", async () => {
    stub(me("member", "r2"));
    const { result } = renderHook(() => useActor(), { wrapper });
    await waitFor(() => expect(result.current.data).toBeDefined());
    expect(result.current.data).toEqual({
      kind: "user",
      resident: { id: "r2", displayName: "Ben", nickname: null, initials: "B" },
      isAdmin: false,
    });
  });

  it("a user without link has no resident; tenant admins are admins", async () => {
    stub(me("tenant_admin", null));
    const { result } = renderHook(() => useActor(), { wrapper });
    await waitFor(() => expect(result.current.data).toBeDefined());
    expect(result.current.data).toEqual({ kind: "user", resident: null, isAdmin: true });
  });

  it("a kiosk is known at once: nobody in particular, never an admin, no /me call", async () => {
    const urls = stub(me("member", "r1"));
    const { result } = renderHook(() => useActor(), { wrapper: kioskWrapper });
    expect(result.current.data).toEqual({ kind: "kiosk", resident: null, isAdmin: false });
    expect(result.current.isPending).toBe(false);
    await waitFor(() => expect(urls.some((url) => url.includes("/residents"))).toBe(true));
    expect(urls).not.toContain("/api/backend/v1/me");
  });

  it("a failing /me is an error, not nobody", async () => {
    stub(
      Response.json(
        { status: 500, code: "internal", title: "x", type: "about:blank" },
        { status: 500 },
      ),
    );
    const { result } = renderHook(() => useActor(), { wrapper });
    await waitFor(() => expect(result.current.isError).toBe(true));
    expect(result.current.data).toBeUndefined();
  });
});
