// SPDX-License-Identifier: MIT
import { QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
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
import { ConfigEditor } from "./ConfigEditor";

/** Catalog of a fictional "clock" module: the tests need some module with a boolean config. */
const clock = {
  meta: { name: "Uhr", description: "Uhrzeit in der Zeitzone der Wohnung." },
  widget: { label: "Uhr", week: "KW {week}" },
  config: {
    show_seconds: {
      label: "Sekunden anzeigen",
      help: "Ohne Sekunden aktualisiert sich die Uhr zum Minutenwechsel.",
    },
  },
};

globalThis.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
} as unknown as typeof ResizeObserver;
Element.prototype.hasPointerCapture ??= () => false;
Element.prototype.scrollIntoView ??= () => {};

afterEach(cleanup);

const schema = {
  type: "object",
  additionalProperties: false,
  properties: {
    show_seconds: { type: "boolean", default: true },
    show_leading_zero: { type: "boolean", default: true },
    label: { type: ["string", "null"], description: "English label" },
  },
};

let latest: ModuleConfig = {};

function Harness({
  errorsIn = [] as { path: string; code: string }[],
  schemaIn = schema as Record<string, unknown>,
}) {
  const [value, setValue] = useState<ModuleConfig>({
    show_seconds: true,
    show_leading_zero: false,
  });
  latest = value;
  return (
    <ConfigEditor
      tenantId="t1"
      instanceId="i1"
      module={{ type: "clock" }}
      schema={schemaIn}
      value={value}
      onChange={setValue}
      errors={errorsIn}
      fileName="uhr"
    />
  );
}

function renderEditor(props = {}) {
  return render(
    <NextIntlClientProvider locale="de" messages={{ ui, errors, modules: { ...modules, clock } }}>
      <QueryClientProvider client={makeQueryClient()}>
        <ToastProvider>
          <Harness {...props} />
        </ToastProvider>
      </QueryClientProvider>
    </NextIntlClientProvider>,
  );
}

describe("ConfigEditor", () => {
  it("shows the generic form with labels from the module catalog", () => {
    renderEditor();
    expect(screen.getByRole("switch", { name: "Sekunden anzeigen" })).toBeTruthy();
    expect(screen.getByLabelText("label")).toBeTruthy();
  });

  it("a module without settings has an empty schema and still shows its form", () => {
    renderEditor({ schemaIn: { type: "object", additionalProperties: false } });
    expect(screen.getByRole("button", { name: "Als YAML exportieren" })).toBeTruthy();
    expect(screen.queryByRole("switch")).toBeNull();
  });

  it("offers YAML export and import but no YAML editor", () => {
    renderEditor();
    expect(screen.queryByRole("tab", { name: "YAML" })).toBeNull();
    expect(screen.queryByLabelText("Konfiguration als YAML")).toBeNull();
    expect(screen.getByRole("button", { name: "Als YAML exportieren" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Als YAML kopieren" })).toBeNull();
    expect(screen.getByRole("button", { name: "Als YAML exportieren" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "YAML importieren" })).toBeTruthy();
  });

  it("imports a YAML file and replaces the configuration", async () => {
    const user = userEvent.setup();
    renderEditor();
    const input = screen.getByLabelText("YAML importieren") as HTMLInputElement;
    await user.upload(input, new File(["show_seconds: false\nlabel: Hof\n"], "uhr.yaml"));
    await waitFor(() =>
      expect(
        screen.getByRole("switch", { name: "Sekunden anzeigen" }).getAttribute("aria-checked"),
      ).toBe("false"),
    );
    expect(latest).toMatchObject({ show_seconds: false, label: "Hof" });
  });

  it("rejects an invalid YAML file and keeps the configuration", async () => {
    const user = userEvent.setup();
    renderEditor();
    const input = screen.getByLabelText("YAML importieren") as HTMLInputElement;
    await user.upload(input, new File(["show_seconds: ["], "kaputt.yaml"));
    expect(await screen.findByText(/Ungültiges YAML in Zeile 1/)).toBeTruthy();
    expect(latest).toEqual({ show_seconds: true, show_leading_zero: false });
  });

  it("shows server errors below the form by path", () => {
    renderEditor({ errorsIn: [{ path: "taks", code: "unknown_field" }] });
    const list = screen.getByRole("list", { name: "Fehler der Konfiguration" });
    expect(list.textContent).toBe("taks: Dieses Feld gibt es nicht.");
  });
});
