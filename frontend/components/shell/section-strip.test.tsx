// SPDX-License-Identifier: MIT
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { ComponentProps, MouseEvent } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { SectionStrip } from "@/components/ui";

// As in Next: `onNavigate` fires for plain clicks only, never for modified ones (new tab).
vi.mock("next/link", () => ({
  default: ({ onNavigate, href, ...props }: ComponentProps<"a"> & { onNavigate?: () => void }) => (
    <a
      {...props}
      href={href}
      onClick={(event: MouseEvent) => {
        event.preventDefault();
        if (!event.metaKey && !event.ctrlKey) onNavigate?.();
      }}
    />
  ),
}));

const NAMES = ["A", "B", "C", "D"];

function strip(current: string) {
  return (
    <SectionStrip
      label="Bereiche"
      items={NAMES.map((name) => ({ href: `/${name}`, label: name, current: name === current }))}
    />
  );
}

const chip = (name: string) => screen.getByRole("link", { name });
const shown = () =>
  screen.getAllByRole("link").find((link) => link.getAttribute("aria-current") === "page")
    ?.textContent;

const scrollTo = vi.fn();
/** The strip is 200 px wide; the chips are 80 px each, 8 px apart, after 16 px of padding. */
let scrollLeft = 0;

beforeEach(() => {
  scrollLeft = 0;
  scrollTo.mockClear();
  HTMLElement.prototype.scrollTo = scrollTo;
  vi.spyOn(HTMLElement.prototype, "scrollLeft", "get").mockImplementation(() => scrollLeft);
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    if (this.tagName !== "A") return new DOMRect(0, 0, 200, 40);
    return new DOMRect(16 + NAMES.indexOf(this.textContent ?? "") * 88 - scrollLeft, 0, 80, 40);
  });
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe("SectionStrip scrolling", () => {
  it("leaves a fully visible chip where it is", () => {
    const view = render(strip("A"));
    view.rerender(strip("B"));
    expect(scrollTo).not.toHaveBeenCalled();
  });

  it("sets the first position instantly, later ones smoothly and only as far as needed", () => {
    const view = render(strip("C"));
    // C spans 192..272 in a 200 px strip: 72 px too far, plus the edge.
    expect(scrollTo).toHaveBeenLastCalledWith({ left: 88, behavior: "instant" });
    scrollLeft = 88;
    view.rerender(strip("D"));
    expect(scrollTo).toHaveBeenLastCalledWith({ left: 176, behavior: "smooth" });
    scrollLeft = 176;
    view.rerender(strip("A"));
    expect(scrollTo).toHaveBeenLastCalledWith({ left: 0, behavior: "smooth" });
  });

  it("is instant again after the strip was gone", () => {
    const view = render(strip("A"));
    view.rerender(<SectionStrip label="Bereiche" items={[]} />);
    view.rerender(strip("D"));
    expect(scrollTo).toHaveBeenLastCalledWith(expect.objectContaining({ behavior: "instant" }));
  });
});

describe("SectionStrip current chip", () => {
  it("keeps the last tapped chip while the route passes an earlier one", () => {
    const view = render(strip("A"));
    fireEvent.click(chip("B"));
    fireEvent.click(chip("C"));
    expect(shown()).toBe("C");
    view.rerender(strip("B"));
    expect(shown()).toBe("C");
    view.rerender(strip("C"));
    expect(shown()).toBe("C");
    view.rerender(strip("A"));
    expect(shown()).toBe("A");
  });

  it("follows the route when it goes somewhere else", () => {
    const view = render(strip("A"));
    fireEvent.click(chip("B"));
    view.rerender(strip("D"));
    expect(shown()).toBe("D");
  });

  it("drops the tapped chip on browser back", () => {
    render(strip("A"));
    fireEvent.click(chip("B"));
    fireEvent.popState(window);
    expect(shown()).toBe("A");
  });

  it("ignores clicks that open a new tab", () => {
    render(strip("A"));
    fireEvent.click(chip("B"), { metaKey: true });
    fireEvent.click(chip("C"), { ctrlKey: true });
    expect(shown()).toBe("A");
  });
});
