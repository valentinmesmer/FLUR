// SPDX-License-Identifier: MIT
import { cleanup, render } from "@testing-library/react";
import { NextIntlClientProvider } from "next-intl";
import type { ReactElement, ReactNode } from "react";
import { afterEach } from "vitest";
import ui from "@/messages/de/ui.json";
import { ToastProvider } from "./toast";

afterEach(cleanup);

// jsdom lacks APIs Radix relies on.
class ResizeObserverStub {
  observe() {}
  unobserve() {}
  disconnect() {}
}
globalThis.ResizeObserver ??= ResizeObserverStub as unknown as typeof ResizeObserver;
Element.prototype.hasPointerCapture ??= () => false;
Element.prototype.setPointerCapture ??= () => {};
Element.prototype.releasePointerCapture ??= () => {};
Element.prototype.scrollIntoView ??= () => {};

function Providers({ children }: { children: ReactNode }) {
  return (
    <NextIntlClientProvider locale="de" messages={{ ui }}>
      <ToastProvider>{children}</ToastProvider>
    </NextIntlClientProvider>
  );
}

/** Renders inside the intl and toast providers; `rerender` keeps them. */
export function renderUi(element: ReactElement) {
  const result = render(<Providers>{element}</Providers>);
  return {
    ...result,
    rerender: (next: ReactElement) => result.rerender(<Providers>{next}</Providers>),
  };
}
