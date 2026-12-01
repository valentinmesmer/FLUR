// SPDX-License-Identifier: MIT
import { QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NextIntlClientProvider } from "next-intl";
import { useState } from "react";
import { afterEach, describe, expect, it } from "vitest";
import { ToastProvider } from "@/components/ui";
import { makeQueryClient } from "@/lib/query";
import errors from "@/messages/de/errors.json";
import modules from "@/messages/de/modules.json";
import ui from "@/messages/de/ui.json";
import type { ModuleConfig } from "@/module-sdk";
import AnalyticsModule from "@/modules/analytics";
import analytics from "@/modules/analytics/messages/de.json";
import { ConfigEditor } from "./ConfigEditor";

globalThis.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
} as unknown as typeof ResizeObserver;
Element.prototype.hasPointerCapture ??= () => false;
Element.prototype.scrollIntoView ??= () => {};

afterEach(cleanup);

/** What `GET /module-types` serves for `analytics` (the Rust `Config` through schemars). */
const schema = {
  $schema: "http://json-schema.org/draft-07/schema#",
  additionalProperties: false,
  definitions: {
    Period: {
      enum: ["since_move_in", "month", "quarter", "half_year", "year", "all"],
      type: "string",
    },
    Section: { enum: ["participation", "tasks", "hours", "delay"], type: "string" },
  },
  properties: {
    default_period: {
      allOf: [{ $ref: "#/definitions/Period" }],
      default: "since_move_in",
      description: "The period the view opens with.",
    },
    sections: {
      default: ["participation", "tasks", "hours", "delay"],
      description: "The evaluations to show.",
      items: { $ref: "#/definitions/Section" },
      minItems: 1,
      type: "array",
    },
  },
  type: "object",
};

let latest: ModuleConfig = {};

function Harness() {
  const [value, setValue] = useState<ModuleConfig>({
    sections: ["participation", "hours"],
    default_period: "month",
  });
  latest = value;
  return (
    <ConfigEditor
      tenantId="t1"
      instanceId="i1"
      module={AnalyticsModule}
      schema={schema}
      value={value}
      onChange={setValue}
      errors={[]}
      fileName="auswertung"
    />
  );
}

function renderForm() {
  return render(
    <NextIntlClientProvider
      locale="de"
      messages={{ ui, errors, modules: { ...modules, analytics } }}
    >
      <QueryClientProvider client={makeQueryClient()}>
        <ToastProvider>
          <Harness />
        </ToastProvider>
      </QueryClientProvider>
    </NextIntlClientProvider>,
  );
}

describe("config form of the analytics module", () => {
  it("lists every evaluation with a switch, no raw schema", () => {
    const { container } = renderForm();
    expect(container.textContent).not.toContain("Unsupported field schema");
    expect(screen.getByText("Letzter Monat")).toBeTruthy();
    const on = (name: string) => screen.getByRole("switch", { name }).getAttribute("aria-checked");
    expect(on("Beteiligung je Mitbewohner")).toBe("true");
    expect(on("Erledigungen nach Uhrzeit")).toBe("true");
    expect(on("Erledigungsquote je Aufgabe")).toBe("false");
  });

  it("switches evaluations on and off and orders the enabled ones", async () => {
    renderForm();
    const user = userEvent.setup();
    await user.click(screen.getByRole("switch", { name: "Erledigungsquote je Aufgabe" }));
    expect(latest.sections).toEqual(["participation", "hours", "tasks"]);
    await user.click(screen.getByRole("button", { name: "Erledigungsquote je Aufgabe nach oben" }));
    expect(latest.sections).toEqual(["participation", "tasks", "hours"]);
    await user.click(screen.getByRole("switch", { name: "Beteiligung je Mitbewohner" }));
    expect(latest.sections).toEqual(["tasks", "hours"]);
  });
});
