// SPDX-License-Identifier: MIT
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { NextIntlClientProvider } from "next-intl";
import { StrictMode } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import errors from "@/messages/de/errors.json";
import invite from "@/messages/de/invite.json";
import ui from "@/messages/de/ui.json";
import { InvitationAccept } from "./invitation-accept";

const post = vi.fn();
const replace = vi.fn();
const forget = vi.fn();

vi.mock("next/navigation", () => ({ useRouter: () => ({ replace }) }));
vi.mock("@/lib/session/actions", () => ({ signOutAction: vi.fn() }));
vi.mock("@/lib/session/invite-actions", () => ({ forgetInvitationAction: () => forget() }));
vi.mock("@/lib/api/client", async (original) => ({
  ...(await original<typeof import("@/lib/api/client")>()),
  api: { POST: (...args: unknown[]) => post(...args) },
}));

function show() {
  render(
    <StrictMode>
      <NextIntlClientProvider locale="de" messages={{ errors, invite, ui }}>
        <QueryClientProvider client={new QueryClient()}>
          <InvitationAccept token="abc" />
        </QueryClientProvider>
      </NextIntlClientProvider>
    </StrictMode>,
  );
}

const clickAccept = () => fireEvent.click(screen.getByRole("button", { name: invite.accept }));

describe("InvitationAccept", () => {
  beforeEach(() => vi.clearAllMocks());

  it("accepts only after a click and opens the flat", async () => {
    post.mockResolvedValue({ data: { slug: "wg" }, response: new Response() });
    show();
    expect(post).not.toHaveBeenCalled();
    clickAccept();
    await waitFor(() => expect(replace).toHaveBeenCalledWith("/t/wg"));
    expect(post).toHaveBeenCalledTimes(1);
    expect(forget).toHaveBeenCalled();
  });

  it.each(["invitation_email_mismatch", "invitation_email_unverified"] as const)(
    "offers signing out and keeps the invitation for %s (I10)",
    async (code) => {
      post.mockResolvedValue({
        error: { code, status: 403 },
        response: new Response(null, { status: 403 }),
      });
      show();
      clickAccept();
      expect(await screen.findByRole("button", { name: invite.signOut })).toBeDefined();
      expect(screen.getByText(errors[code])).toBeDefined();
      expect(forget).not.toHaveBeenCalled();
    },
  );
});
