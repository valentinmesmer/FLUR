// SPDX-License-Identifier: MIT
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { NextIntlClientProvider } from "next-intl";
import { afterEach, describe, expect, it, vi } from "vitest";
import views from "@/messages/de/views.json";
import type { TileSize } from "@/module-sdk";
import { SizePicker } from "./SizePicker";

afterEach(cleanup);

function show(sizes: TileSize[], value: TileSize, onChange = vi.fn()) {
  render(
    <NextIntlClientProvider locale="de" messages={{ views }}>
      <SizePicker sizes={sizes} value={value} onChange={onChange} />
    </NextIntlClientProvider>,
  );
  return onChange;
}

describe("SizePicker", () => {
  it("offers exactly the sizes the module has and reports the choice", () => {
    const onChange = show(["1x1", "2x2"], "1x1");
    expect(screen.getAllByRole("radio")).toHaveLength(2);
    expect(screen.queryByLabelText("2 × 1")).toBeNull();
    fireEvent.click(screen.getByLabelText("2 × 2"));
    expect(onChange).toHaveBeenCalledWith("2x2");
  });

  it("shows a single size without a choice", () => {
    show(["2x1"], "2x1");
    const radios = screen.getAllByRole("radio") as HTMLInputElement[];
    expect(radios).toHaveLength(1);
    expect(radios[0]?.disabled).toBe(true);
  });
});
