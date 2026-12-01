// SPDX-License-Identifier: MIT
import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { QrCode } from "./qr-code";

describe("QrCode", () => {
  it("renders an accessible SVG with dark modules", () => {
    const { container } = render(<QrCode value="https://flur.example/kiosk" label="QR" />);
    expect(screen.getByRole("img", { name: "QR" })).toBeTruthy();
    expect(container.querySelector("path")?.getAttribute("d")?.length).toBeGreaterThan(100);
  });
});
