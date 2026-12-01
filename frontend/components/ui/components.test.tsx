// SPDX-License-Identifier: MIT
import { screen } from "@testing-library/react";
import { Plus } from "lucide-react";
import { describe, expect, it } from "vitest";
import { DataTable } from "./data-table";
import { Dialog } from "./dialog";
import { Icon } from "./icon";
import { IconButton } from "./icon-button";
import { ListRow } from "./list";
import { Panel, PanelHostTitle } from "./panel";
import { EmptyState } from "./states";
import { Stepper } from "./stepper";
import { renderUi } from "./test-utils";

describe("ListRow href", () => {
  it("renders the row as a link with the row text", () => {
    renderUi(
      <ul>
        <ListRow href="/t/flat/chores" secondary="Heute">
          Müll
        </ListRow>
      </ul>,
    );
    const link = screen.getByRole("link", { name: /Müll/ });
    expect(link.getAttribute("href")).toBe("/t/flat/chores");
    expect(link.querySelector("svg")).not.toBeNull();
  });
});

describe("DataTable on the phone", () => {
  it("renders stacked rows with header labels", () => {
    renderUi(
      <DataTable
        label="Mitglieder"
        columns={[
          {
            id: "name",
            header: "Name",
            cell: (r: { id: string; name: string; role: string }) => r.name,
          },
          { id: "role", header: "Rolle", cell: (r) => r.role },
        ]}
        rows={[{ id: "1", name: "Anna", role: "Admin" }]}
        getRowId={(r) => r.id}
        errorMessage="Fehler"
        emptyMessage="Leer"
      />,
    );
    const lists = screen.getAllByRole("list", { hidden: true });
    const phone = lists.find((el) => el.className.includes("sm:hidden"));
    expect(phone?.textContent).toContain("Anna");
    const term = phone?.querySelector("dt");
    expect(term?.textContent).toBe("Rolle");
    expect(term?.nextElementSibling?.textContent).toBe("Admin");
  });
});

describe("IconButton", () => {
  it("keeps its accessible label", () => {
    renderUi(
      <IconButton label="Hinzufügen">
        <Icon icon={Plus} />
      </IconButton>,
    );
    expect(screen.getByRole("button", { name: "Hinzufügen" })).toBeDefined();
  });
});

describe("EmptyState in a Panel", () => {
  it("draws no own border", () => {
    renderUi(
      <Panel title="Aufgaben">
        <EmptyState message="Nichts zu tun." />
      </Panel>,
    );
    const box = screen.getByText("Nichts zu tun.").parentElement;
    expect(box?.className).not.toContain("border");
  });
});

describe("Dialog", () => {
  it("renders title, description and footer", () => {
    renderUi(
      <Dialog
        open
        title="Titel"
        description="Beschreibung"
        footer={<button type="button">Ok</button>}
      >
        Inhalt
      </Dialog>,
    );
    expect(screen.getByText("Titel")).toBeDefined();
    expect(screen.getByText("Beschreibung")).toBeDefined();
    expect(screen.getByRole("button", { name: "Ok" })).toBeDefined();
  });
});

describe("Panel under a host title", () => {
  it("leaves out the heading the host already shows and keeps the action", () => {
    renderUi(
      <PanelHostTitle value="Einkaufsliste">
        <Panel title="Einkaufsliste" action={<button type="button">Hinzufügen</button>}>
          <p>Milch</p>
        </Panel>
      </PanelHostTitle>,
    );
    expect(screen.queryByRole("heading", { name: "Einkaufsliste" })).toBeNull();
    expect(screen.getByRole("region", { name: "Einkaufsliste" })).toBeDefined();
    expect(screen.getByRole("button", { name: "Hinzufügen" })).toBeDefined();
  });

  it("keeps the heading of a panel with another title", () => {
    renderUi(
      <PanelHostTitle value="Einkaufsliste">
        <Panel title="Vorräte">
          <p>Reis</p>
        </Panel>
      </PanelHostTitle>,
    );
    expect(screen.getByRole("heading", { name: "Vorräte" })).toBeDefined();
  });
});

describe("DataTable actions on the phone", () => {
  it("renders an actions column as a button row without label, not as a meta line", () => {
    renderUi(
      <DataTable<{ id: string; name: string }>
        label="Bewohner:innen"
        columns={[
          { id: "name", header: "Name", cell: (r) => r.name },
          {
            id: "actions",
            header: "Aktionen",
            actions: true,
            cell: () => <button type="button">Auszug eintragen</button>,
          },
        ]}
        rows={[{ id: "1", name: "Sona" }]}
        getRowId={(r) => r.id}
        errorMessage="Fehler"
        emptyMessage="Leer"
      />,
    );
    const lists = screen.getAllByRole("list", { hidden: true });
    const phone = lists.find((el) => el.className.includes("sm:hidden"));
    expect(phone?.querySelector("dt")).toBeNull();
    expect(phone?.textContent).not.toContain("Aktionen");
    expect(phone?.textContent).toContain("Auszug eintragen");
  });
});

describe("Stepper", () => {
  it("pages both ways and offers the way back only when asked to", () => {
    const calls: string[] = [];
    renderUi(
      <Stepper
        title="Dezember"
        previousLabel="Zurück"
        nextLabel="Weiter"
        nextDisabled
        onPrevious={() => calls.push("previous")}
        onNext={() => calls.push("next")}
      />,
    );
    screen.getByRole("button", { name: "Zurück" }).click();
    screen.getByRole("button", { name: "Weiter" }).click();
    expect(calls).toEqual(["previous"]);
    expect(screen.getAllByRole("button")).toHaveLength(2);
  });
});
