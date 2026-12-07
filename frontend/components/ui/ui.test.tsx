// SPDX-License-Identifier: MIT
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Home } from "lucide-react";
import { type ReactElement, useState } from "react";
import { describe, expect, it, vi } from "vitest";
import { DatePicker } from "./date-picker";
import {
  Badge,
  Button,
  Checkbox,
  ConfirmDialog,
  DataTable,
  Dialog,
  EmptyState,
  ErrorState,
  FormField,
  getInitials,
  Icon,
  IconButton,
  Initials,
  Input,
  List,
  ListRow,
  NavGroups,
  PageHeader,
  Panel,
  PanelCollapseListener,
  RadioGroup,
  SectionStrip,
  Select,
  Sheet,
  Sidebar,
  Skeleton,
  StaleNotice,
  Switch,
  TabBar,
  Tabs,
  TabsContent,
  TabsList,
  TabsTrigger,
  Textarea,
  ThemeProvider,
  Tile,
  type TileLine,
  type TileSize,
  TileSizeProvider,
  TileToggle,
  useTheme,
  useToast,
} from "./index";
import { renderUi } from "./test-utils";

function DialogHarness() {
  const [open, setOpen] = useState(false);
  return (
    <>
      <Button onClick={() => setOpen(true)}>Öffnen</Button>
      <Dialog open={open} onOpenChange={setOpen} title="Einladung" description="Link per E-Mail">
        <p>Körper</p>
      </Dialog>
    </>
  );
}

function ToastHarness({ onAction, plain = false }: { onAction: () => void; plain?: boolean }) {
  const { toast } = useToast();
  return (
    <Button
      onClick={() =>
        toast(
          plain
            ? { title: "Gelöscht" }
            : { title: "Gelöscht", actionLabel: "Rückgängig", onAction },
        )
      }
    >
      Los
    </Button>
  );
}

function ThemeProbe() {
  const { theme, setTheme, setTransientTheme, setScale } = useTheme();
  return (
    <>
      <span>{theme}</span>
      <button type="button" onClick={() => setTheme("dark")}>
        dunkel
      </button>
      <button type="button" onClick={() => setTransientTheme("dark")}>
        dunkel-fluechtig
      </button>
      <button type="button" onClick={() => setTheme("system")}>
        system
      </button>
      <button type="button" onClick={() => setScale("kiosk")}>
        kiosk
      </button>
    </>
  );
}

describe("Button and IconButton", () => {
  it("defaults to type=button and fires onClick; disabled does not", async () => {
    const onClick = vi.fn();
    renderUi(
      <>
        <Button onClick={onClick}>Speichern</Button>
        <Button disabled onClick={onClick}>
          Gesperrt
        </Button>
      </>,
    );
    const button = screen.getByRole("button", { name: "Speichern" });
    expect(button.getAttribute("type")).toBe("button");
    await userEvent.click(button);
    await userEvent.click(screen.getByRole("button", { name: "Gesperrt" }));
    expect(onClick).toHaveBeenCalledTimes(1);
  });

  it("IconButton is named by its label", () => {
    renderUi(
      <IconButton label="Einstellungen öffnen">
        <Icon icon={Home} />
      </IconButton>,
    );
    expect(screen.getByRole("button", { name: "Einstellungen öffnen" })).toBeDefined();
  });
});

describe("FormField", () => {
  it("wires label, help and error to the input", () => {
    renderUi(
      <FormField label="Name" help="Hilfe" error="Fehler" required>
        <Input />
      </FormField>,
    );
    const input = screen.getByRole("textbox", { name: "Name" });
    expect(input.getAttribute("aria-invalid")).toBe("true");
    expect(input.getAttribute("aria-required")).toBe("true");
    const described = input.getAttribute("aria-describedby")?.split(" ") ?? [];
    expect(described).toHaveLength(2);
    expect(document.getElementById(described[0] ?? "")?.textContent).toBe("Hilfe");
    expect(document.getElementById(described[1] ?? "")?.textContent).toBe("Fehler");
  });

  it("labels Textarea, Checkbox and Switch", async () => {
    const onChange = vi.fn();
    renderUi(
      <>
        <FormField label="Notiz">
          <Textarea />
        </FormField>
        <FormField label="Gelesen" layout="inline">
          <Checkbox onCheckedChange={onChange} />
        </FormField>
        <FormField label="Mail" layout="inline">
          <Switch />
        </FormField>
      </>,
    );
    expect(screen.getByRole("textbox", { name: "Notiz" })).toBeDefined();
    await userEvent.click(screen.getByLabelText("Gelesen"));
    expect(onChange).toHaveBeenCalledWith(true);
    const toggle = screen.getByRole("switch", { name: "Mail" });
    await userEvent.click(toggle);
    expect(toggle.getAttribute("aria-checked")).toBe("true");
  });

  it("RadioGroup is named by the legend and arrow keys move the selection", async () => {
    const onValueChange = vi.fn();
    renderUi(
      <FormField label="Rhythmus" layout="group">
        <RadioGroup
          defaultValue="a"
          onValueChange={onValueChange}
          options={[
            { value: "a", label: "Wöchentlich" },
            { value: "b", label: "Monatlich", description: "Am Ersten" },
          ]}
        />
      </FormField>,
    );
    expect(screen.getByRole("radiogroup", { name: "Rhythmus" })).toBeDefined();
    const first = screen.getByRole("radio", { name: "Wöchentlich" });
    expect(first.getAttribute("aria-checked")).toBe("true");
    await userEvent.click(screen.getByRole("radio", { name: "Monatlich" }));
    expect(onValueChange).toHaveBeenCalledWith("b");
    expect(
      screen.getByRole("radio", { name: "Monatlich" }).getAttribute("aria-describedby"),
    ).toBeTruthy();
  });

  it("Select opens with the keyboard and selects an option", async () => {
    const onValueChange = vi.fn();
    renderUi(
      <FormField label="Zimmer">
        <Select
          placeholder="Wählen"
          onValueChange={onValueChange}
          options={[
            { value: "1", label: "Zimmer 1" },
            { value: "2", label: "Zimmer 2" },
          ]}
        />
      </FormField>,
    );
    const trigger = screen.getByRole("combobox", { name: "Zimmer" });
    expect(trigger.textContent).toContain("Wählen");
    trigger.focus();
    await userEvent.keyboard("{Enter}");
    await userEvent.click(await screen.findByRole("option", { name: "Zimmer 2" }));
    expect(onValueChange).toHaveBeenCalledWith("2");
  });
});

describe("Tabs", () => {
  it("switches panels by click and arrow keys", async () => {
    renderUi(
      <Tabs defaultValue="form">
        <TabsList aria-label="Ansicht">
          <TabsTrigger value="form">Formular</TabsTrigger>
          <TabsTrigger value="yaml">YAML</TabsTrigger>
        </TabsList>
        <TabsContent value="form">Formularinhalt</TabsContent>
        <TabsContent value="yaml">Textinhalt</TabsContent>
      </Tabs>,
    );
    expect(screen.getByRole("tab", { name: "Formular" }).getAttribute("aria-selected")).toBe(
      "true",
    );
    screen.getByRole("tab", { name: "Formular" }).focus();
    await userEvent.keyboard("{ArrowRight}");
    expect(screen.getByRole("tab", { name: "YAML" }).getAttribute("aria-selected")).toBe("true");
    expect(screen.getByRole("tabpanel").textContent).toBe("Textinhalt");
  });
});

describe("Panel", () => {
  it("is a named region and collapses with aria-expanded", async () => {
    renderUi(
      <Panel title="Aufgabenplan" collapsible action={<Button>Alle</Button>}>
        <p>Inhalt</p>
      </Panel>,
    );
    expect(screen.getByRole("region", { name: "Aufgabenplan" })).toBeDefined();
    const toggle = screen.getByRole("button", { name: "Bereich einklappen" });
    expect(toggle.getAttribute("aria-expanded")).toBe("true");
    await userEvent.click(toggle);
    expect(
      screen.getByRole("button", { name: "Bereich ausklappen" }).getAttribute("aria-expanded"),
    ).toBe("false");
    expect(screen.getByText("Inhalt").closest("[hidden]")).not.toBeNull();
  });

  it("reports user toggles to onCollapsedChange, and to a host listener without one", async () => {
    const own = vi.fn();
    const host = vi.fn();
    renderUi(
      <PanelCollapseListener value={host}>
        <Panel title="Eigen" collapsible onCollapsedChange={own}>
          <p>a</p>
        </Panel>
        <Panel title="Fremd" collapsible>
          <p>b</p>
        </Panel>
      </PanelCollapseListener>,
    );
    const [first, second] = screen.getAllByRole("button", { name: "Bereich einklappen" });
    await userEvent.click(first as HTMLElement);
    await userEvent.click(second as HTMLElement);
    expect(own).toHaveBeenCalledExactlyOnceWith(true);
    expect(host).toHaveBeenCalledExactlyOnceWith(true);
  });

  it("starts collapsed on request", () => {
    renderUi(
      <Panel title="Vorräte" collapsible defaultCollapsed>
        <p>Inhalt</p>
      </Panel>,
    );
    expect(screen.getByText("Inhalt").closest("[hidden]")).not.toBeNull();
  });

  it("reports nesting in development", () => {
    const error = vi.spyOn(console, "error").mockImplementation(() => {});
    renderUi(
      <Panel title="Außen">
        <Panel title="Innen">x</Panel>
      </Panel>,
    );
    expect(error).toHaveBeenCalled();
    error.mockRestore();
  });
});

describe("List and ListRow", () => {
  it("renders list semantics, selected state and interactive rows", async () => {
    const onSelect = vi.fn();
    renderUi(
      <List aria-label="Aufgaben">
        <ListRow selected trailing="heute">
          Wäsche waschen
        </ListRow>
        <ListRow onSelect={onSelect}>Altglas</ListRow>
      </List>,
    );
    expect(
      within(screen.getByRole("list", { name: "Aufgaben" })).getAllByRole("listitem"),
    ).toHaveLength(2);
    await userEvent.click(screen.getByRole("button", { name: "Altglas" }));
    expect(onSelect).toHaveBeenCalled();
  });
});

describe("Badge", () => {
  it("shows status text", () => {
    renderUi(<Badge tone="warning">Überfällig</Badge>);
    expect(screen.getByText("Überfällig")).toBeDefined();
  });
});

describe("Dialog and Sheet", () => {
  it("Dialog is modal, labelled and closes with Escape", async () => {
    renderUi(<DialogHarness />);
    await userEvent.click(screen.getByRole("button", { name: "Öffnen" }));
    const dialog = await screen.findByRole("dialog", { name: "Einladung" });
    expect(dialog.getAttribute("aria-describedby")).toBeTruthy();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("Sheet closes with its close button", async () => {
    const onOpenChange = vi.fn();
    renderUi(
      <Sheet open onOpenChange={onOpenChange} title="Zimmer">
        <p>Felder</p>
      </Sheet>,
    );
    await userEvent.click(await screen.findByRole("button", { name: "Schließen" }));
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });

  it("destructive ConfirmDialog names the object, focuses cancel and confirms", async () => {
    const onConfirm = vi.fn();
    const onOpenChange = vi.fn();
    renderUi(
      <ConfirmDialog
        open
        onOpenChange={onOpenChange}
        title="Raum löschen"
        description="Nicht rückgängig zu machen."
        destructive
        objectName="Gemeinschaftsraum"
        confirmLabel="Raum löschen"
        onConfirm={onConfirm}
      />,
    );
    const dialog = await screen.findByRole("alertdialog", { name: "Raum löschen" });
    expect(within(dialog).getByText("Gemeinschaftsraum")).toBeDefined();
    await waitFor(() => expect(document.activeElement?.textContent).toBe("Abbrechen"));
    await userEvent.click(within(dialog).getByRole("button", { name: "Raum löschen" }));
    expect(onConfirm).toHaveBeenCalled();
    await waitFor(() => expect(onOpenChange).toHaveBeenCalledWith(false));
  });

  it("ConfirmDialog stays open when onConfirm throws", async () => {
    const onOpenChange = vi.fn();
    renderUi(
      <ConfirmDialog
        open
        onOpenChange={onOpenChange}
        title="Senden"
        description="Wirklich?"
        confirmLabel="Senden"
        onConfirm={() => {
          throw new Error("nope");
        }}
      />,
    );
    await userEvent.click(await screen.findByRole("button", { name: "Senden" }));
    expect(onOpenChange).not.toHaveBeenCalled();
  });
});

describe("Toast", () => {
  it("shows a toast with an undo action and dismisses it", async () => {
    const onAction = vi.fn();
    renderUi(<ToastHarness onAction={onAction} />);
    await userEvent.click(screen.getByRole("button", { name: "Los" }));
    await userEvent.click(await screen.findByRole("button", { name: "Rückgängig" }));
    expect(onAction).toHaveBeenCalled();
    await waitFor(() => expect(screen.queryByRole("button", { name: "Rückgängig" })).toBeNull());
  });

  it("dismisses with the close button", async () => {
    renderUi(<ToastHarness onAction={() => {}} plain />);
    await userEvent.click(screen.getByRole("button", { name: "Los" }));
    await userEvent.click(await screen.findByRole("button", { name: "Meldung schließen" }));
    await waitFor(() => expect(screen.queryByText("Gelöscht")).toBeNull());
  });
});

describe("States", () => {
  it("EmptyState shows one sentence and one action", () => {
    renderUi(<EmptyState message="Noch nichts." action={<Button>Hinzufügen</Button>} />);
    expect(screen.getByText("Noch nichts.")).toBeDefined();
    expect(screen.getAllByRole("button")).toHaveLength(1);
  });

  it("ErrorState is an alert with a retry", async () => {
    const onRetry = vi.fn();
    renderUi(<ErrorState message="Das hat nicht geklappt." onRetry={onRetry} />);
    expect(screen.getByRole("alert").textContent).toContain("Das hat nicht geklappt.");
    await userEvent.click(screen.getByRole("button", { name: "Erneut versuchen" }));
    expect(onRetry).toHaveBeenCalled();
  });

  it("StaleNotice announces politely with default text", () => {
    renderUi(<StaleNotice />);
    expect(screen.getByRole("status").textContent).toContain("veraltet");
  });
});

describe("Skeleton", () => {
  it("is invisible for 300 ms, then visible", () => {
    vi.useFakeTimers();
    try {
      const { container } = renderUi(<Skeleton className="h-4 w-8" />);
      const node = container.querySelector("[data-skeleton]") as HTMLElement;
      expect(node.getAttribute("data-visible")).toBe("false");
      expect(node.className).toContain("invisible");
      act(() => {
        vi.advanceTimersByTime(299);
      });
      expect(node.getAttribute("data-visible")).toBe("false");
      act(() => {
        vi.advanceTimersByTime(1);
      });
      expect(node.getAttribute("data-visible")).toBe("true");
      expect(node.className).not.toContain("invisible");
    } finally {
      vi.useRealTimers();
    }
  });
});

describe("Initials", () => {
  it("computes initials", () => {
    expect(getInitials("Anna Meier")).toBe("AM");
    expect(getInitials("anna")).toBe("A");
    expect(getInitials("Jean-Luc Picard")).toBe("JP");
    expect(getInitials("Ada Maria Lovelace")).toBe("AL");
    expect(getInitials("  ")).toBe("?");
    expect(getInitials("élodie dupont")).toBe("ÉD");
  });

  it("is an image with the name, or hidden when decorative", () => {
    renderUi(
      <>
        <Initials name="Anna Meier" />
        <Initials name="Jonas Keller" decorative />
      </>,
    );
    expect(screen.getByRole("img", { name: "Anna Meier" })).toBeDefined();
    expect(screen.queryByRole("img", { name: "Jonas Keller" })).toBeNull();
  });
});

type Row = { id: string; name: string };
const columns = [
  { id: "name", header: "Name", sortable: true, cell: (row: Row) => row.name },
  { id: "x", header: "Rolle", cell: () => "Mitglied" },
];
const baseProps = {
  label: "Mitglieder",
  columns,
  getRowId: (row: Row) => row.id,
  emptyMessage: "Keine Mitglieder.",
  errorMessage: "Laden fehlgeschlagen.",
};

describe("DataTable", () => {
  it("renders rows, sorts through the server callback and paginates", async () => {
    const onSortChange = vi.fn();
    const onPageChange = vi.fn();
    renderUi(
      <DataTable
        {...baseProps}
        rows={[
          { id: "1", name: "Anna" },
          { id: "2", name: "Jonas" },
        ]}
        sort={{ columnId: "name", direction: "asc" }}
        onSortChange={onSortChange}
        pagination={{ page: 1, pageSize: 2, total: 5, onPageChange }}
      />,
    );
    expect(screen.getByRole("table", { name: "Mitglieder" })).toBeDefined();
    expect(screen.getAllByRole("row")).toHaveLength(3);
    expect(screen.getByRole("columnheader", { name: /Name/ }).getAttribute("aria-sort")).toBe(
      "ascending",
    );
    await userEvent.click(screen.getByRole("button", { name: "Absteigend sortieren nach Name" }));
    expect(onSortChange).toHaveBeenCalledWith({ columnId: "name", direction: "desc" });
    expect(screen.getByText("1–2 von 5")).toBeDefined();
    expect(screen.getByText("Seite 1 von 3")).toBeDefined();
    expect(
      (screen.getByRole("button", { name: "Vorherige Seite" }) as HTMLButtonElement).disabled,
    ).toBe(true);
    await userEvent.click(screen.getByRole("button", { name: "Nächste Seite" }));
    expect(onPageChange).toHaveBeenCalledWith(2);
  });

  it("never reorders rows itself", () => {
    renderUi(
      <DataTable
        {...baseProps}
        rows={[
          { id: "2", name: "Zora" },
          { id: "1", name: "Anna" },
        ]}
        sort={{ columnId: "name", direction: "asc" }}
        onSortChange={() => {}}
      />,
    );
    const cells = screen.getAllByRole("cell").filter((cell) => cell.textContent !== "Mitglied");
    expect(cells.map((cell) => cell.textContent)).toEqual(["Zora", "Anna"]);
  });

  it("handles loading, empty, error and stale", async () => {
    const onRetry = vi.fn();
    const { rerender } = renderUi(<DataTable {...baseProps} rows={undefined} loading />);
    expect(document.querySelectorAll("[data-skeleton]").length).toBeGreaterThan(0);
    rerender(<DataTable {...baseProps} rows={[]} />);
    expect(screen.getByText("Keine Mitglieder.")).toBeDefined();
    rerender(<DataTable {...baseProps} rows={undefined} error onRetry={onRetry} />);
    await userEvent.click(screen.getByRole("button", { name: "Erneut versuchen" }));
    expect(onRetry).toHaveBeenCalled();
    rerender(<DataTable {...baseProps} rows={[{ id: "1", name: "Anna" }]} stale />);
    expect(screen.getByRole("status")).toBeDefined();
    expect(screen.getAllByText("Anna").length).toBeGreaterThan(0);
  });
});

describe("PageHeader", () => {
  it("PageHeader renders the h1, description and actions", () => {
    renderUi(
      <PageHeader
        title="Mitglieder"
        description="Wer wohnt hier."
        actions={<Button>Einladen</Button>}
      />,
    );
    expect(screen.getByRole("heading", { level: 1, name: "Mitglieder" })).toBeDefined();
    expect(screen.getByRole("button", { name: "Einladen" })).toBeDefined();
  });

  it("PageHeader renders a back link above the title", () => {
    renderUi(<PageHeader title="Kalender" back={{ href: "/t/a", label: "Heute" }} />);
    expect(screen.getByRole("link", { name: "Heute" }).getAttribute("href")).toBe("/t/a");
  });
});

describe("Navigation", () => {
  const items = [
    { href: "/a", label: "Übersicht", icon: Home },
    { href: "/b", label: "Mitglieder", current: true },
  ];

  it("Sidebar is a named landmark with section headings and one current row", () => {
    renderUi(
      <Sidebar
        label="Hauptnavigation"
        header={<p>WG</p>}
        sections={[{ title: "Wohnung", items }]}
      />,
    );
    const nav = screen.getByRole("navigation", { name: "Hauptnavigation" });
    expect(within(nav).getByRole("heading", { name: "Wohnung" })).toBeDefined();
    expect(within(nav).getByRole("link", { name: "Mitglieder" }).getAttribute("aria-current")).toBe(
      "page",
    );
    expect(
      within(nav).getByRole("link", { name: "Übersicht" }).getAttribute("aria-current"),
    ).toBeNull();
  });

  it("TabBar is fixed to the bottom and marks the current tab", () => {
    renderUi(<TabBar label="Hauptnavigation" items={items} />);
    const nav = screen.getByRole("navigation", { name: "Hauptnavigation" });
    expect(nav.className).toContain("fixed");
    expect(within(nav).getByRole("link", { name: "Mitglieder" }).getAttribute("aria-current")).toBe(
      "page",
    );
  });

  it("SectionStrip renders nothing without items and chips with them", () => {
    const { container } = renderUi(<SectionStrip label="Bereiche" items={[]} />);
    expect(container.querySelector("nav")).toBeNull();
    renderUi(<SectionStrip label="Bereiche" items={items} />);
    const strip = screen.getByRole("navigation", { name: "Bereiche" });
    expect(within(strip).getAllByRole("link")).toHaveLength(2);
  });

  it("NavGroups inset opens other sites in a new tab", () => {
    renderUi(
      <NavGroups
        sections={[
          { items: [{ href: "https://example.org", label: "Quellcode", external: true }] },
        ]}
      />,
    );
    const link = screen.getByRole("link", { name: "Quellcode" });
    expect(link.getAttribute("target")).toBe("_blank");
    expect(link.getAttribute("rel")).toBe("noopener noreferrer");
  });
});

describe("ThemeProvider", () => {
  it("sets data-theme and data-scale on <html> and persists the theme", async () => {
    window.localStorage.clear();
    renderUi(
      <ThemeProvider>
        <ThemeProbe />
      </ThemeProvider>,
    );
    fireEvent.click(screen.getByText("dunkel"));
    await waitFor(() => expect(document.documentElement.getAttribute("data-theme")).toBe("dark"));
    expect(window.localStorage.getItem("flur-theme")).toBe("dark");
    fireEvent.click(screen.getByText("kiosk"));
    await waitFor(() => expect(document.documentElement.getAttribute("data-scale")).toBe("kiosk"));
    fireEvent.click(screen.getByText("system"));
    await waitFor(() => expect(document.documentElement.hasAttribute("data-theme")).toBe(false));
  });

  it("setTransientTheme applies the theme but never writes the storage key", async () => {
    window.localStorage.clear();
    renderUi(
      <ThemeProvider>
        <ThemeProbe />
      </ThemeProvider>,
    );
    fireEvent.click(screen.getByText("dunkel-fluechtig"));
    await waitFor(() => expect(document.documentElement.getAttribute("data-theme")).toBe("dark"));
    expect(window.localStorage.getItem("flur-theme")).toBeNull();
  });

  it("does not persist without a storage key", () => {
    window.localStorage.clear();
    renderUi(
      <ThemeProvider storageKey={null}>
        <ThemeProbe />
      </ThemeProvider>,
    );
    fireEvent.click(screen.getByText("dunkel"));
    expect(window.localStorage.getItem("flur-theme")).toBeNull();
  });
});

describe("Tile", () => {
  const lines = (count: number, extra: Partial<TileLine> = {}): TileLine[] =>
    Array.from({ length: count }, (_, index) => ({
      key: `k${index + 1}`,
      primary: `Artikel ${index + 1}`,
      ...extra,
    }));
  const inSize = (size: TileSize, tile: ReactElement) =>
    renderUi(<TileSizeProvider size={size}>{tile}</TileSizeProvider>);
  const figure = { value: 7, caption: "Artikel zu kaufen" };
  // The hidden measuring probe is aria-hidden, so only the visible list is found.
  const rows = () => screen.queryAllByRole("listitem");

  it("TLG1: 1x1 shows label and figure, no line", () => {
    inSize("1x1", <Tile label="Einkauf" figure={figure} summary="7 Artikel" lines={lines(12)} />);
    expect(screen.getByText("Einkauf")).toBeDefined();
    expect(screen.getByText("7")).toBeDefined();
    expect(screen.getByText("Artikel zu kaufen")).toBeDefined();
    expect(screen.queryByText("7 Artikel")).toBeNull();
    expect(rows()).toHaveLength(0);
  });

  it("TLG2: 2x1 shows the summary in the header, no figure, three lines", () => {
    inSize("2x1", <Tile label="Einkauf" figure={figure} summary="7 Artikel" lines={lines(12)} />);
    expect(screen.getByText("7 Artikel")).toBeDefined();
    expect(screen.queryByText("Artikel zu kaufen")).toBeNull();
    expect(screen.queryByText("7")).toBeNull();
    expect(rows()).toHaveLength(3);
  });

  it("TLG3: 4x2 shows no figure and eight lines without layout", () => {
    inSize("4x2", <Tile label="Einkauf" figure={figure} lines={lines(30)} />);
    expect(screen.queryByText("7")).toBeNull();
    expect(rows()).toHaveLength(8);
  });

  it("TL5: a wide tile spreads its lines over the columns side by side", () => {
    vi.stubGlobal(
      "ResizeObserver",
      class {
        observe() {}
        disconnect() {}
      },
    );
    const width = vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(1200);
    const height = vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(400);
    const line = vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockReturnValue(40);
    inSize("4x2", <Tile label="Abfahrten" figure={figure} lines={lines(7)} />);
    expect(rows()).toHaveLength(7);
    // Without the toast viewport (an `ol`) and the hidden measuring list.
    const columns = screen.getAllByRole("list").filter((list) => list.tagName === "UL");
    expect(columns.map((list) => list.children.length)).toEqual([3, 3, 1]);
    for (const spy of [width, height, line]) spy.mockRestore();
    vi.unstubAllGlobals();
  });

  it("TLG18: names start after the shared lead column, else at the left edge", () => {
    inSize(
      "2x1",
      <Tile
        label="Kalender"
        lines={[
          { key: "a", primary: "Abfluss", trailing: "!" },
          { key: "b", primary: "Biomüll", lead: "Sa., 5.12." },
        ]}
      />,
    );
    // jsdom has no layout: the grid placement is what lines the names up (TL16).
    const name = (text: string) => screen.getByText(text).className;
    expect(name("Abfluss")).toContain("col-start-1");
    expect(name("Abfluss")).toContain("col-end-3");
    expect(name("Biomüll")).toContain("col-start-2");
    expect(name("Biomüll")).toContain("col-end-4");
    for (const row of rows()) expect(row.className).toContain("grid-cols-subgrid");
  });

  it("TLG4: 1x2 does not render the secondary part", () => {
    inSize(
      "1x2",
      <Tile label="Einkauf" figure={figure} lines={lines(2, { secondary: "Zusatz" })} />,
    );
    expect(rows()).toHaveLength(2);
    expect(screen.queryByText("Zusatz")).toBeNull();
  });

  it("the secondary part shows from 2x1", () => {
    inSize(
      "2x2",
      <Tile label="Einkauf" figure={figure} lines={lines(1, { secondary: "Zusatz" })} />,
    );
    expect(screen.getAllByText("Zusatz").length).toBeGreaterThan(0);
  });

  it("TLG10: 2x1 ignores groups: no headings, original order", () => {
    const grouped = [
      { key: "a1", primary: "A eins", group: "A" },
      { key: "b1", primary: "B eins", group: "B" },
      { key: "a2", primary: "A zwei", group: "A" },
    ];
    inSize("2x1", <Tile label="Einkauf" figure={figure} summary="3" lines={grouped} />);
    expect(rows().map((row) => row.textContent)).toEqual(["A eins", "B eins", "A zwei"]);
  });

  it("2x2 shows group headings, regrouped", () => {
    const grouped = [
      { key: "a1", primary: "A eins", group: "A" },
      { key: "b1", primary: "B eins", group: "B" },
      { key: "a2", primary: "A zwei", group: "A" },
    ];
    inSize("2x2", <Tile label="Einkauf" figure={figure} lines={grouped} />);
    expect(rows().map((row) => row.textContent)).toEqual(["A", "A eins", "A zwei", "B", "B eins"]);
  });

  it("TLG15: 2x1 with order shows only the first group's lines, no headings", () => {
    const day = [
      { key: "h1", primary: "Heute eins", group: "Heute" },
      { key: "m1", primary: "Morgen eins", group: "Morgen" },
      { key: "h2", primary: "Heute zwei", group: "Heute" },
    ];
    inSize("2x1", <Tile label="Kalender" summary="2 heute" lines={day} groupFill="order" />);
    expect(rows().map((row) => row.textContent)).toEqual(["Heute eins", "Heute zwei"]);
  });

  it("order at 2x2 fills groups top to bottom with headings", () => {
    const day = [
      ...lines(5, { group: "Heute" }),
      { key: "m1", primary: "Morgen eins", group: "Morgen" },
    ];
    inSize("2x2", <Tile label="Kalender" lines={day} groupFill="order" />);
    expect(rows().map((row) => row.textContent)).toEqual([
      "Heute",
      "Artikel 1",
      "Artikel 2",
      "Artikel 3",
      "Artikel 4",
      "Artikel 5",
      "Morgen",
      "Morgen eins",
    ]);
  });

  it("TLG11: a message replaces figure and lines, the label stays", () => {
    inSize(
      "2x2",
      <Tile label="Einkauf" figure={figure} lines={lines(3)} message="Nichts zu kaufen." />,
    );
    expect(screen.getByText("Einkauf")).toBeDefined();
    expect(screen.getByText("Nichts zu kaufen.")).toBeDefined();
    expect(screen.queryByText("7")).toBeNull();
    expect(rows()).toHaveLength(0);
  });

  it("TLG19: a toggle takes the lead's place and ticks", () => {
    const onToggle = vi.fn();
    const line = {
      key: "a",
      primary: "Müll",
      lead: "morgen",
      toggle: <TileToggle checked={false} label="Müll abhaken" onToggle={onToggle} />,
    };
    inSize("2x1", <Tile label="Kalender" summary="1 heute" lines={[line]} />);
    fireEvent.click(screen.getByRole("checkbox", { name: "Müll abhaken" }));
    expect(onToggle).toHaveBeenCalledOnce();
    expect(screen.queryByText("morgen")).toBeNull();
  });

  it("loading shows a skeleton instead of figure and lines", () => {
    const { container } = inSize(
      "2x2",
      <Tile label="Einkauf" figure={figure} lines={lines(3)} loading />,
    );
    expect(screen.getByText("Einkauf")).toBeDefined();
    expect(screen.queryByText("7")).toBeNull();
    expect(rows()).toHaveLength(0);
    expect(container.querySelector("[data-skeleton]")).not.toBeNull();
  });

  it("TLG21: a scene of the size's shape replaces the list; 1x1 keeps the figure", () => {
    const content = {
      label: "Wetter",
      figure: { value: "7" },
      lines: [{ key: "a", primary: "Zeile" }],
      summary: "Zusammenfassung",
      scenes: { row: <p>Reihe</p>, block: <p>Block</p> },
    };
    const at = (size: TileSize) => {
      const view = inSize(size, <Tile {...content} />);
      return view.unmount;
    };
    let unmount = at("2x1");
    expect(screen.getByText("Reihe")).toBeTruthy();
    expect(screen.queryByText("Zeile")).toBeNull();
    expect(screen.queryByText("Zusammenfassung")).toBeNull();
    unmount();
    unmount = at("2x2");
    expect(screen.getByText("Block")).toBeTruthy();
    unmount();
    // No scene for the column shape: the list is the fallback.
    unmount = at("1x2");
    expect(screen.getByText("Zeile")).toBeTruthy();
    unmount();
    at("1x1");
    expect(screen.getByText("7")).toBeTruthy();
    expect(screen.queryByText("Block")).toBeNull();
  });

  it("TLG12: a figure-only tile shows the figure alone at 1x1 and with its facts from 2x1", () => {
    const clock = <Tile label="Uhr" figure={{ value: "07:40" }} facts={["Montag", "KW 47"]} />;
    const { unmount } = inSize("1x1", clock);
    expect(screen.getByText("07:40")).toBeDefined();
    expect(screen.queryByText("Montag")).toBeNull();
    unmount();
    inSize("2x1", clock);
    expect(screen.getByText("07:40")).toBeDefined();
    expect(screen.getByText("Montag")).toBeDefined();
    expect(screen.getByText("KW 47")).toBeDefined();
  });

  it("facts are not shown next to a list", () => {
    inSize("2x1", <Tile label="Einkauf" summary="3" facts={["Seit Einzug"]} lines={lines(3)} />);
    expect(screen.queryByText("Seit Einzug")).toBeNull();
  });
});

describe("DatePicker", () => {
  it("starts empty and picks a day from the calendar", async () => {
    const user = userEvent.setup();
    const onValueChange = vi.fn();
    renderUi(<DatePicker value="" onValueChange={onValueChange} max="2026-11-20" clearable />);
    const trigger = screen.getByRole("button", { name: "Datum wählen" });
    await user.click(trigger);
    await user.click(await screen.findByRole("button", { name: "Jahr wählen" }));
    await user.click(screen.getByRole("button", { name: "1990" }));
    await user.click(screen.getByRole("button", { name: "15" }));
    expect(onValueChange).toHaveBeenCalledWith(expect.stringMatching(/^1990-\d{2}-15$/));
  });

  it("shows the value formatted and can clear it", async () => {
    const user = userEvent.setup();
    const onValueChange = vi.fn();
    renderUi(<DatePicker value="2026-11-12" onValueChange={onValueChange} clearable />);
    await user.click(screen.getByRole("button", { name: /12\.11\.2026/ }));
    await user.click(await screen.findByRole("button", { name: "Datum entfernen" }));
    expect(onValueChange).toHaveBeenCalledWith("");
  });
});
