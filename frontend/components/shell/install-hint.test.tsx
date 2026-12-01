// SPDX-License-Identifier: MIT
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { NextIntlClientProvider } from "next-intl";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import shell from "@/messages/de/shell.json";
import ui from "@/messages/de/ui.json";
import { INSTALL_HINT_KEY, InstallHint } from "./install-hint";

const IPHONE =
  "Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Mobile/15E148 Safari/604.1";

function Providers({ children }: { children: ReactNode }) {
  return (
    <NextIntlClientProvider locale="de" messages={{ shell, ui }}>
      {children}
    </NextIntlClientProvider>
  );
}

function device(userAgent: string, standalone = false) {
  vi.spyOn(window.navigator, "userAgent", "get").mockReturnValue(userAgent);
  vi.stubGlobal(
    "matchMedia",
    vi.fn((query: string) => ({ matches: standalone && query.includes("standalone") })),
  );
}

beforeEach(() => window.localStorage.clear());
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe("InstallHint", () => {
  it("explains Share → Add to Home Screen on an iPhone", async () => {
    device(IPHONE);
    render(<InstallHint />, { wrapper: Providers });
    expect(await screen.findByRole("heading", { name: shell.install.title })).toBeTruthy();
    expect(screen.getByText("Zum Home-Bildschirm")).toBeTruthy();
    expect(screen.queryByRole("button", { name: shell.install.install })).toBeNull();
  });

  it("offers one install button once the browser fired its install offer", async () => {
    device("Mozilla/5.0 (Linux; Android 15) Chrome/131.0 Mobile");
    render(<InstallHint />, { wrapper: Providers });
    const offer = Object.assign(new Event("beforeinstallprompt"), {
      prompt: vi.fn(async () => {}),
      userChoice: Promise.resolve({ outcome: "accepted" as const }),
    });
    window.dispatchEvent(offer);
    fireEvent.click(await screen.findByRole("button", { name: shell.install.install }));
    expect(offer.prompt).toHaveBeenCalledOnce();
  });

  it("shows nothing in the installed app", async () => {
    device(IPHONE, true);
    const { container } = render(<InstallHint />, { wrapper: Providers });
    await Promise.resolve();
    expect(container.textContent).toBe("");
  });

  it("stays hidden on this device once dismissed", async () => {
    device(IPHONE);
    const first = render(<InstallHint />, { wrapper: Providers });
    fireEvent.click(await screen.findByRole("button", { name: shell.install.dismiss }));
    expect(screen.queryByRole("heading", { name: shell.install.title })).toBeNull();
    expect(window.localStorage.getItem(INSTALL_HINT_KEY)).toBe("dismissed");
    first.unmount();
    const { container } = render(<InstallHint />, { wrapper: Providers });
    await Promise.resolve();
    expect(container.textContent).toBe("");
  });
});
