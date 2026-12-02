// SPDX-License-Identifier: MIT
import type { UseQueryResult } from "@tanstack/react-query";
import { cleanup, render, screen } from "@testing-library/react";
import { NextIntlClientProvider } from "next-intl";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ToastProvider } from "@/components/ui";
import { createFormatter } from "@/lib/format";
import admin from "@/messages/de/admin.json";
import errors from "@/messages/de/errors.json";
import ui from "@/messages/de/ui.json";
import { AuditTable } from "./audit-table";
import type { AuditEventView } from "./queries";

afterEach(cleanup);

function renderRow(partial: Partial<AuditEventView>) {
  const row: AuditEventView = {
    id: 1,
    created_at: "2026-12-02T17:05:00Z",
    actor_type: "user",
    actor_role: "tenant_admin",
    action: "chores.assignment.completed",
    ...partial,
  };
  const query = {
    data: { items: [row], total: 1 },
    isError: false,
    error: null,
    refetch: vi.fn(),
  } as unknown as UseQueryResult<{ items: AuditEventView[]; total: number }, unknown>;
  render(
    <NextIntlClientProvider locale="de" messages={{ admin, ui, errors }}>
      <ToastProvider>
        <AuditTable
          query={query}
          page={1}
          onPageChange={vi.fn()}
          format={createFormatter({ locale: "de", timeZone: "Europe/Berlin" })}
        />
      </ToastProvider>
    </NextIntlClientProvider>,
  );
}

describe("AuditTable", () => {
  it("names the actor with the role below, and whom the action concerned", () => {
    renderRow({ actor_name: "Anna", subject_name: "Ben" });
    expect(screen.getAllByText("Anna").length).toBeGreaterThan(0);
    expect(screen.getAllByText(admin.audit.roles.tenant_admin).length).toBeGreaterThan(0);
    expect(screen.getAllByText("für Ben").length).toBeGreaterThan(0);
  });

  it("shows only the role without a name and no subject line without a subject", () => {
    renderRow({ actor_role: "global_admin", actor_name: null, subject_name: null });
    expect(screen.getAllByText(admin.audit.roles.global_admin).length).toBeGreaterThan(0);
    expect(screen.queryByText(/^für /)).toBeNull();
  });
});
