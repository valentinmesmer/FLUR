// SPDX-License-Identifier: MIT
import { render, screen } from "@testing-library/react";
import { NextIntlClientProvider } from "next-intl";
import { describe, expect, it } from "vitest";
import { createFormatter, useFormat } from "./format";

const instant = "2026-11-12T22:30:00Z";

function Probe() {
  const f = useFormat();
  return <p>{f.time(instant)}</p>;
}

describe("createFormatter", () => {
  // CL1: tenant Europe/Berlin, browser in UTC, instant 2026-11-12T22:30:00Z -> shows 23:30
  it("CL1 shows tenant time zone, not the browser zone", () => {
    const tenant = createFormatter({ locale: "de", timeZone: "Europe/Berlin" });
    const browserUtc = createFormatter({ locale: "de", timeZone: "UTC" });
    expect(tenant.time(instant)).toBe("23:30");
    expect(browserUtc.time(instant)).toBe("22:30");
  });

  it("moves the calendar day across midnight in the tenant zone", () => {
    const f = createFormatter({ locale: "de", timeZone: "Europe/Berlin" });
    expect(f.date("2026-11-12T23:30:00Z", { day: "2-digit", month: "2-digit" })).toBe("13.11.");
  });

  it("falls back to the browser zone without a tenant zone", () => {
    const f = createFormatter({ locale: "de" });
    expect(f.timeZone).toBe(Intl.DateTimeFormat().resolvedOptions().timeZone);
  });

  it("formats numbers per locale", () => {
    expect(createFormatter({ locale: "de" }).number(1234.5)).toBe("1.234,5");
    expect(createFormatter({ locale: "en" }).number(1234.5)).toBe("1,234.5");
  });

  it("formats relative time against an injected now", () => {
    const f = createFormatter({ locale: "de", timeZone: "UTC" });
    const now = "2026-11-12T12:00:00Z";
    expect(f.relative("2026-11-12T10:00:00Z", now)).toBe("vor 2 Stunden");
    expect(f.relative("2026-11-13T12:00:00Z", now)).toBe("morgen");
  });
});

describe("useFormat", () => {
  it("uses the time zone of the intl provider", () => {
    render(
      <NextIntlClientProvider locale="de" timeZone="Europe/Berlin" messages={{}}>
        <Probe />
      </NextIntlClientProvider>,
    );
    expect(screen.getByText("23:30")).toBeTruthy();
  });
});
