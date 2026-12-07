// SPDX-License-Identifier: MIT
import { fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NextIntlClientProvider } from "next-intl";
import { beforeEach, describe, expect, it, vi } from "vitest";
import admin from "@/messages/de/admin.json";
import errors from "@/messages/de/errors.json";
import ui from "@/messages/de/ui.json";
import { InviteMemberDialog } from "./invite-member-dialog";

const mutate = vi.fn();

vi.mock("./queries", () => ({
  useInvitees: () => ({ isPending: false, isError: false, data: { residents: [], members: [] } }),
  useCreateInvitation: () => ({ mutate, isPending: false, isError: false }),
}));

function show(fixedRole?: "member" | "tenant_admin") {
  render(
    <NextIntlClientProvider locale="de" messages={{ admin, errors, ui }}>
      <InviteMemberDialog
        open
        onOpenChange={() => {}}
        tenantId="t1"
        timeZone="Europe/Berlin"
        fixedRole={fixedRole}
      />
    </NextIntlClientProvider>,
  );
}

async function openResidentOptions() {
  screen.getByRole("combobox", { name: new RegExp(admin.invitations.residentLabel) }).focus();
  await userEvent.keyboard("{Enter}");
}

describe("InviteMemberDialog: access without a resident", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    // jsdom has no layout: Radix Select scrolls the chosen option into view.
    Element.prototype.scrollIntoView = vi.fn();
  });

  it("offers no resident-less access for the role member", async () => {
    show("member");
    await openResidentOptions();
    expect(
      await screen.findByRole("option", { name: admin.invitations.residentNew }),
    ).toBeDefined();
    expect(screen.queryByRole("option", { name: admin.invitations.residentNone })).toBeNull();
  });

  it("sends without_resident for a tenant admin who picks it", async () => {
    show("tenant_admin");
    await openResidentOptions();
    await userEvent.click(
      await screen.findByRole("option", { name: admin.invitations.residentNone }),
    );
    fireEvent.change(
      screen.getByRole("textbox", { name: new RegExp(`^${admin.invitations.emailLabel}`) }),
      {
        target: { value: "vermieter@example.org" },
      },
    );
    fireEvent.click(screen.getByRole("button", { name: admin.invitations.create }));
    expect(mutate).toHaveBeenCalledWith(
      { role: "tenant_admin", email: "vermieter@example.org", without_resident: true },
      expect.anything(),
    );
  });
});
