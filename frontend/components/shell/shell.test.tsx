// SPDX-License-Identifier: MIT
import { QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NextIntlClientProvider } from "next-intl";
import type { ReactNode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ToastProvider } from "@/components/ui";
import { SOURCE_CODE_URL } from "@/lib/project";
import { makeQueryClient } from "@/lib/query";
import adminMessages from "@/messages/de/admin.json";
import auth from "@/messages/de/auth.json";
import common from "@/messages/de/common.json";
import errors from "@/messages/de/errors.json";
import me from "@/messages/de/me.json";
import shell from "@/messages/de/shell.json";
import ui from "@/messages/de/ui.json";
import { AppShell } from "./app-shell";
import { MeView } from "./me-view";
import { navModel } from "./nav-items";

let pathname = "/me";
vi.mock("next/navigation", () => ({
  usePathname: () => pathname,
  useRouter: () => ({ push: vi.fn() }),
}));
vi.mock("@/lib/session/actions", () => ({ signOutAction: vi.fn() }));

// jsdom lacks APIs Radix relies on.
globalThis.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
} as unknown as typeof ResizeObserver;

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

function Providers({ children }: { children: ReactNode }) {
  return (
    <NextIntlClientProvider
      locale="de"
      messages={{
        admin: adminMessages,
        auth,
        common,
        errors,
        me,
        shell,
        ui,
        platform: { layout: {} },
      }}
    >
      <QueryClientProvider client={makeQueryClient()}>
        <ToastProvider>{children}</ToastProvider>
      </QueryClientProvider>
    </NextIntlClientProvider>
  );
}

function stubMe(body: unknown, status = 200) {
  vi.stubGlobal(
    "fetch",
    vi.fn(async () => Response.json(body, { status })),
  );
}

const membership = (slug: string, role: "member" | "tenant_admin") => ({
  tenant_id: `id-${slug}`,
  slug,
  name: `WG ${slug}`,
  role,
  resident_id: null,
});

describe("navModel", () => {
  const keys = (links: { labelKey: string }[]) => links.map((link) => link.labelKey);

  it("in a flat: the flat's pages as tabs, Verwaltung only for flat admins, no strip outside it", () => {
    const base = { pathname: "/t/a", slug: "a" };
    expect(keys(navModel({ ...base, tenantAdmin: false }).tabs)).toEqual([
      "shell.nav.overview",
      "shell.nav.profile",
    ]);
    const admin = navModel({ ...base, tenantAdmin: true, globalAdmin: true });
    expect(keys(admin.tabs)).toEqual([
      "shell.nav.overview",
      "shell.nav.profile",
      "shell.nav.admin",
    ]);
    expect(admin.strip).toEqual([]);
    expect(admin.sections.map((section) => section.titleKey)).toEqual([
      "shell.nav.flat",
      "admin.layout.label",
      undefined,
    ]);
  });

  it("a module page keeps Übersicht current, the page it links back to", () => {
    const model = navModel({ pathname: "/t/a/m/x", slug: "a", tenantAdmin: false });
    expect(model.tabs.filter((link) => link.current).map((link) => link.labelKey)).toEqual([
      "shell.nav.overview",
    ]);
  });

  it("inside the flat administration: the sections as strip, exactly one current entry", () => {
    const model = navModel({ pathname: "/t/a/admin/members", slug: "a", tenantAdmin: true });
    expect(model.strip.filter((link) => link.current).map((link) => link.href)).toEqual([
      "/t/a/admin/members",
    ]);
    expect(model.tabs.filter((link) => link.current).map((link) => link.labelKey)).toEqual([
      "shell.nav.admin",
    ]);
    const sidebarCurrent = model.sections.flatMap((section) =>
      section.links.filter((link) => link.current),
    );
    expect(sidebarCurrent.map((link) => link.href)).toEqual(["/t/a/admin/members"]);
  });

  it("outside a flat: the flat list, plus the platform with its sections for platform admins", () => {
    const base = { pathname: "/admin/users", tenantAdmin: false };
    expect(keys(navModel(base).tabs)).toEqual(["shell.nav.flats"]);
    const model = navModel({ ...base, globalAdmin: true });
    expect(model.tabs.map((link) => [link.labelKey, link.current])).toEqual([
      ["shell.nav.flats", false],
      ["shell.nav.platform", true],
    ]);
    expect(model.strip.find((link) => link.current)?.href).toBe("/admin/users");
  });
});

describe("AppShell", () => {
  it("shows the empty state when the user has no flat yet", async () => {
    pathname = "/me";
    stubMe({
      user: { id: "u", display_name: "Ada Lovelace" },
      global_admin: false,
      memberships: [],
    });
    render(
      <Providers>
        <AppShell legal={{}}>
          <MeView />
        </AppShell>
      </Providers>,
    );
    expect(await screen.findByText(me.tenants.empty)).toBeTruthy();
    expect(screen.queryByText(shell.nav.admin)).toBeNull();
  });

  it("lists memberships and hides admin navigation for plain members", async () => {
    pathname = "/t/a";
    stubMe({
      user: { id: "u", display_name: "Ada Lovelace" },
      global_admin: false,
      memberships: [membership("a", "member"), membership("b", "tenant_admin")],
    });
    render(
      <Providers>
        <AppShell tenantSlug="a" legal={{}}>
          <p>Inhalt</p>
        </AppShell>
      </Providers>,
    );
    expect(await screen.findByText("Inhalt")).toBeTruthy();
    for (const link of screen.getAllByRole("link", { name: shell.nav.overview })) {
      expect(link.getAttribute("aria-current")).toBe("page");
    }
    expect(screen.queryByRole("link", { name: shell.nav.admin })).toBeNull();
  });

  it("shows the same flat tabs to a member and an admin, Verwaltung added for the admin", async () => {
    for (const role of ["member", "tenant_admin"] as const) {
      pathname = "/t/a";
      stubMe({
        user: { id: "u", display_name: "Ada Lovelace" },
        global_admin: false,
        memberships: [membership("a", role)],
      });
      render(
        <Providers>
          <AppShell tenantSlug="a" legal={{}}>
            <p>Inhalt</p>
          </AppShell>
        </Providers>,
      );
      await screen.findByText("Inhalt");
      const [, tabBar] = screen.getAllByRole("navigation", { name: shell.nav.label });
      const tabs = within(tabBar as HTMLElement)
        .getAllByRole("link")
        .map((link) => [link.textContent, link.getAttribute("href")]);
      expect(tabs).toEqual([
        [shell.nav.overview, "/t/a"],
        [shell.nav.profile, "/t/a/profile"],
        ...(role === "tenant_admin" ? [[shell.nav.admin, "/t/a/admin/general"]] : []),
      ]);
      expect(screen.queryByRole("button", { name: "Mehr" })).toBeNull();
      cleanup();
    }
  });

  it("shows the admin sections as a chip strip inside the administration", async () => {
    pathname = "/t/a/admin/members";
    stubMe({
      user: { id: "u", display_name: "Ada Lovelace" },
      global_admin: false,
      memberships: [membership("a", "tenant_admin")],
    });
    render(
      <Providers>
        <AppShell tenantSlug="a" legal={{}}>
          <p>Inhalt</p>
        </AppShell>
      </Providers>,
    );
    await screen.findByText("Inhalt");
    const strip = screen.getByRole("navigation", { name: shell.nav.sections });
    const current = within(strip).getByRole("link", { name: adminMessages.layout.members });
    expect(current.getAttribute("aria-current")).toBe("page");
  });

  it("keeps the account menu to name, e-mail, flat list, source code and sign out", async () => {
    pathname = "/t/a";
    stubMe({
      user: { id: "u", display_name: "Ada Lovelace", email: "ada@example.org" },
      global_admin: false,
      memberships: [membership("a", "member")],
    });
    render(
      <Providers>
        <AppShell tenantSlug="a" legal={{}}>
          <p>Inhalt</p>
        </AppShell>
      </Providers>,
    );
    const [trigger] = await screen.findAllByRole("button", { name: "Kontomenü von Ada Lovelace" });
    await userEvent.click(trigger as HTMLElement);
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("ada@example.org")).toBeTruthy();
    expect(within(dialog).getByRole("link", { name: shell.userMenu.account })).toBeTruthy();
    const source = within(dialog).getByRole("link", { name: shell.userMenu.sourceCode });
    expect(source.getAttribute("href")).toBe(SOURCE_CODE_URL);
    expect(source.getAttribute("rel")).toBe("noopener noreferrer");
    expect(within(dialog).queryByRole("link", { name: common.legal.imprint })).toBeNull();
    expect(within(dialog).getByRole("button", { name: shell.userMenu.signOut })).toBeTruthy();
  });

  it("lists the operator's imprint and privacy notice only when configured", async () => {
    pathname = "/t/a";
    stubMe({
      user: { id: "u", display_name: "Ada Lovelace" },
      global_admin: false,
      memberships: [membership("a", "member")],
    });
    render(
      <Providers>
        <AppShell tenantSlug="a" legal={{ imprint: "https://example.org/impressum" }}>
          <p>Inhalt</p>
        </AppShell>
      </Providers>,
    );
    const [trigger] = await screen.findAllByRole("button", { name: "Kontomenü von Ada Lovelace" });
    await userEvent.click(trigger as HTMLElement);
    const dialog = await screen.findByRole("dialog");
    const imprint = within(dialog).getByRole("link", { name: common.legal.imprint });
    expect(imprint.getAttribute("href")).toBe("https://example.org/impressum");
    expect(imprint.getAttribute("rel")).toBe("noopener noreferrer");
    expect(within(dialog).queryByRole("link", { name: common.legal.privacy })).toBeNull();
  });

  it("switches flats from the top bar with several memberships, plain text with one", async () => {
    pathname = "/t/a";
    stubMe({
      user: { id: "u", display_name: "Ada Lovelace" },
      global_admin: false,
      memberships: [membership("a", "member"), membership("b", "member")],
    });
    render(
      <Providers>
        <AppShell tenantSlug="a" legal={{}}>
          <p>Inhalt</p>
        </AppShell>
      </Providers>,
    );
    const [switcher] = await screen.findAllByRole("button", { name: "WG a – Wohnung wechseln" });
    await userEvent.click(switcher as HTMLElement);
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByRole("link", { name: "WG b" }).getAttribute("href")).toBe("/t/b");
  });

  it("shows the admin entry for tenant admins", async () => {
    pathname = "/t/b";
    stubMe({
      user: { id: "u" },
      global_admin: false,
      memberships: [membership("b", "tenant_admin")],
    });
    render(
      <Providers>
        <AppShell tenantSlug="b" legal={{}}>
          <p>Inhalt</p>
        </AppShell>
      </Providers>,
    );
    const [link] = await screen.findAllByRole("link", { name: shell.nav.admin });
    expect(link?.getAttribute("href")).toBe("/t/b/admin/general");
  });

  it("explains an unknown flat instead of rendering the page", async () => {
    pathname = "/t/zzz";
    stubMe({ user: { id: "u" }, global_admin: false, memberships: [membership("a", "member")] });
    render(
      <Providers>
        <AppShell tenantSlug="zzz" legal={{}}>
          <p>Inhalt</p>
        </AppShell>
      </Providers>,
    );
    expect(await screen.findByText(shell.unknownTenant)).toBeTruthy();
    expect(screen.queryByText("Inhalt")).toBeNull();
  });

  it("shows a translated error with retry when /me fails", async () => {
    pathname = "/me";
    stubMe(
      { type: "about:blank", title: "Forbidden", status: 403, code: "forbidden", detail: "x" },
      403,
    );
    render(
      <Providers>
        <AppShell legal={{}}>
          <p>Inhalt</p>
        </AppShell>
      </Providers>,
    );
    await waitFor(() => expect(screen.getByRole("alert").textContent).toContain(errors.forbidden));
    expect(screen.getByRole("button", { name: ui.common.retry })).toBeTruthy();
  });
});
