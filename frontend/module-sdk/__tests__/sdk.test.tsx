// SPDX-License-Identifier: MIT
import { QueryClientProvider } from "@tanstack/react-query";
import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { Clock } from "lucide-react";
import { NextIntlClientProvider } from "next-intl";
import type { ReactNode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ApiError } from "@/lib/api/errors";
import { makeQueryClient } from "@/lib/query";
import {
  defineModule,
  ModuleHost,
  useFormat,
  useInstanceMutation,
  useInstanceQuery,
  useModuleTranslations,
} from "..";

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

const instance = { id: "i1" };

function setup() {
  const client = makeQueryClient();
  const wrapper = ({ children }: { children: ReactNode }) => (
    <NextIntlClientProvider locale="de" messages={{ modules: { demo: { hello: "Hallo" } } }}>
      <QueryClientProvider client={client}>
        <ModuleHost tenantId="t1" actorKind="user" timeZone="Europe/Berlin" moduleType="demo">
          {children}
        </ModuleHost>
      </QueryClientProvider>
    </NextIntlClientProvider>
  );
  return { client, wrapper };
}

describe("useInstanceQuery", () => {
  it("GETs the instance route through the BFF with the documented key", async () => {
    const fetchMock = vi.fn(async (_url: string) => Response.json({ n: 1 }));
    vi.stubGlobal("fetch", fetchMock);
    const { client, wrapper } = setup();
    const { result } = renderHook(
      () => useInstanceQuery<{ n: number }>(instance, "/items?limit=3"),
      { wrapper },
    );
    await waitFor(() => expect(result.current.data).toEqual({ n: 1 }));
    expect(fetchMock.mock.calls[0]?.[0]).toBe(
      "/api/backend/v1/tenants/t1/instances/i1/items?limit=3",
    );
    expect(client.getQueryData(["t1", "instance", "i1", "/items?limit=3"])).toEqual({ n: 1 });
  });

  it("fails with ApiError carrying the problem code", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async () =>
        Response.json(
          { status: 404, code: "instance_disabled", title: "x", type: "about:blank" },
          { status: 404 },
        ),
      ),
    );
    const { wrapper } = setup();
    const { result } = renderHook(() => useInstanceQuery(instance, "/x", { retry: false }), {
      wrapper,
    });
    await waitFor(() => expect(result.current.error).toBeInstanceOf(ApiError));
    expect((result.current.error as ApiError).code).toBe("instance_disabled");
  });

  it("rejects paths that climb", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);
    const { wrapper } = setup();
    const { result } = renderHook(() => useInstanceQuery(instance, "/../x", { retry: false }), {
      wrapper,
    });
    await waitFor(() => expect(result.current.isError).toBe(true));
    expect(fetchMock).not.toHaveBeenCalled();
  });
});

describe("useInstanceMutation", () => {
  it("applies an optimistic update, rolls back on error and invalidates the instance", async () => {
    let fail = true;
    vi.stubGlobal(
      "fetch",
      vi.fn(async () =>
        fail
          ? Response.json(
              { status: 409, code: "conflict", title: "x", type: "about:blank" },
              { status: 409 },
            )
          : new Response(null, { status: 204 }),
      ),
    );
    const { client, wrapper } = setup();
    client.setQueryData(["t1", "instance", "i1", "/list"], ["a"]);
    const invalidate = vi.spyOn(client, "invalidateQueries");
    const { result } = renderHook(
      () =>
        useInstanceMutation<void, string, string[]>(instance, (id) => `/items/${id}/done`, {
          optimistic: {
            path: "/list",
            update: (current, id) => (current ?? []).filter((entry) => entry !== id),
          },
        }),
      { wrapper },
    );
    await act(async () => {
      await result.current.mutateAsync("a").catch(() => undefined);
    });
    expect(client.getQueryData(["t1", "instance", "i1", "/list"])).toEqual(["a"]); // rolled back
    fail = false;
    await act(async () => {
      await result.current.mutateAsync("a");
    });
    expect(invalidate).toHaveBeenCalledWith({ queryKey: ["t1", "instance", "i1"] });
  });
});

describe("host-bound hooks", () => {
  it("translate from the module catalog and format in the tenant zone", () => {
    const { wrapper } = setup();
    const { result } = renderHook(() => ({ t: useModuleTranslations(), f: useFormat() }), {
      wrapper,
    });
    expect(result.current.t("hello")).toBe("Hallo");
    expect(result.current.f.time("2026-11-12T22:30:00Z")).toBe("23:30");
  });

  it("throw outside a host", () => {
    expect(() => renderHook(() => useFormat())).toThrow(/ModuleHost/);
  });
});

const Widget = () => null;

const NoTile = () => null;

describe("defineModule", () => {
  it("validates the declaration", () => {
    expect(() =>
      defineModule({
        type: "Bad Type",
        icon: Clock,
        Widget,
        sizes: ["1x1"],
        Tile: NoTile,
        messages: { de: async () => ({ default: {} }) },
      }),
    ).toThrow();
    const module = defineModule({
      type: "demo",
      icon: Clock,
      Widget,
      sizes: ["1x1", "2x2"],
      Tile: NoTile,
      messages: { de: async () => ({ default: {} }) },
    });
    expect(module.type).toBe("demo");
    const bad = {
      type: "demo",
      icon: Clock,
      Widget,
      messages: { de: async () => ({ default: {} }) },
    };
    expect(() => defineModule({ ...bad, sizes: [], Tile: NoTile })).toThrow();
    expect(() => defineModule({ ...bad, sizes: ["1x1", "1x1"], Tile: NoTile })).toThrow(/distinct/);
  });
});
