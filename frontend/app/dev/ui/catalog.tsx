// SPDX-License-Identifier: MIT
"use client";

import { Bell, Home, Pencil, Settings, Users } from "lucide-react";
import { useLocale, useTranslations } from "next-intl";
import { type ReactNode, useMemo, useState } from "react";
import { InstallHint } from "@/components/shell/install-hint";
import { type NavGroup, type NavLink, navModel } from "@/components/shell/nav-items";
import {
  Badge,
  Button,
  buttonVariants,
  Checkbox,
  CodeEditor,
  ConfirmDialog,
  cn,
  DataTable,
  type DataTableSort,
  DatePicker,
  Dialog,
  EmptyState,
  ErrorState,
  FormField,
  Icon,
  IconButton,
  Initials,
  Input,
  List,
  ListRow,
  Monogram,
  NavGroups,
  type NavLinkItem,
  type NavSection,
  PageHeader,
  Panel,
  RadioGroup,
  Select,
  Sheet,
  Skeleton,
  SkeletonText,
  StaleNotice,
  Stepper,
  Switch,
  stripChipClass,
  Tabs,
  TabsContent,
  TabsList,
  TabsTrigger,
  Textarea,
  TILE_SIZES,
  Tile,
  type TileLine,
  type TileSize,
  TileSizeProvider,
  TileToggle,
  TimeInput,
  tabClass,
  useTheme,
  useToast,
  Wordmark,
} from "@/components/ui";
import { createFormatter } from "@/lib/format";

/** `[token, class names]`; class names are literal so Tailwind sees them. */
const SURFACES: ReadonlyArray<[string, string]> = [
  ["bg", "bg-bg"],
  ["surface", "bg-surface"],
  ["surface-sunken", "bg-surface-sunken"],
  ["border", "bg-border"],
  ["border-strong", "bg-border-strong"],
  ["accent-soft", "bg-accent-soft"],
];
const INK: ReadonlyArray<[string, string]> = [
  ["text", "bg-text"],
  ["text-muted", "bg-text-muted"],
  ["accent", "bg-accent"],
  ["accent-contrast", "bg-accent-contrast"],
  ["warning", "bg-warning"],
  ["danger", "bg-danger"],
];
const CATEGORIES: ReadonlyArray<[string, string]> = [
  ["slate", "bg-category-slate-bg text-category-slate-fg"],
  ["green", "bg-category-green-bg text-category-green-fg"],
  ["teal", "bg-category-teal-bg text-category-teal-fg"],
  ["blue", "bg-category-blue-bg text-category-blue-fg"],
  ["violet", "bg-category-violet-bg text-category-violet-fg"],
  ["rose", "bg-category-rose-bg text-category-rose-fg"],
  ["amber", "bg-category-amber-bg text-category-amber-fg"],
  ["brown", "bg-category-brown-bg text-category-brown-fg"],
];

interface Member {
  id: string;
  name: string;
  role: "admin" | "member";
  joined: string;
}

const MEMBERS: readonly Member[] = [
  { id: "m1", name: "Anna Meier", role: "admin", joined: "2024-03-01" },
  { id: "m2", name: "Jonas Keller", role: "member", joined: "2024-03-01" },
  { id: "m3", name: "Lea Hoffmann", role: "member", joined: "2024-09-15" },
  { id: "m4", name: "Mehmet Yildiz", role: "member", joined: "2025-01-10" },
  { id: "m5", name: "Sophie Wagner", role: "member", joined: "2025-04-22" },
  { id: "m6", name: "Tim Becker", role: "member", joined: "2025-10-01" },
  { id: "m7", name: "Ida Schulz", role: "member", joined: "2026-02-14" },
];
const PAGE_SIZE = 5;

function Section({ id, title, children }: { id: string; title: string; children: ReactNode }) {
  return (
    <section aria-labelledby={`${id}-title`} className="flex flex-col gap-6">
      <h2 id={`${id}-title`} className="border-b border-border pb-2 text-xl font-semibold">
        {title}
      </h2>
      {children}
    </section>
  );
}

function Demo({ title, children }: { title?: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-3">
      {title ? <h3 className="text-md font-semibold text-text-muted">{title}</h3> : null}
      {children}
    </div>
  );
}

function ThemeControls() {
  const t = useTranslations("ui.dev.settings");
  const { theme, setTheme, scale, setScale } = useTheme();
  const themes = [
    ["light", t("themeLight")],
    ["dark", t("themeDark")],
    ["system", t("themeSystem")],
  ] as const;
  const scales = [
    ["default", t("scaleDefault")],
    ["kiosk", t("scaleKiosk")],
  ] as const;
  return (
    <div className="flex flex-wrap items-center gap-4">
      <fieldset className="flex gap-1">
        <legend className="sr-only">{t("theme")}</legend>
        {themes.map(([value, label]) => (
          <Button
            key={value}
            variant={theme === value ? "primary" : "secondary"}
            aria-pressed={theme === value}
            onClick={() => setTheme(value)}
          >
            {label}
          </Button>
        ))}
      </fieldset>
      <fieldset className="flex gap-1">
        <legend className="sr-only">{t("scale")}</legend>
        {scales.map(([value, label]) => (
          <Button
            key={value}
            variant={scale === value ? "primary" : "secondary"}
            aria-pressed={scale === value}
            onClick={() => setScale(value)}
          >
            {label}
          </Button>
        ))}
      </fieldset>
    </div>
  );
}

function Colors() {
  const t = useTranslations("ui.dev");
  return (
    <Section id="colors" title={t("sections.colors")}>
      <Demo title={t("colors.surfaces")}>
        <div className="grid grid-cols-2 gap-3 sm:grid-cols-3 md:grid-cols-6">
          {SURFACES.map(([name, classes]) => (
            <div key={name} className="flex flex-col gap-1">
              <div className={`h-14 rounded-sm border border-border-strong ${classes}`} />
              <span className="text-xs text-text-muted">{name}</span>
            </div>
          ))}
        </div>
      </Demo>
      <Demo title={t("colors.accent")}>
        <div className="grid grid-cols-2 gap-3 sm:grid-cols-3 md:grid-cols-6">
          {INK.map(([name, classes]) => (
            <div key={name} className="flex flex-col gap-1">
              <div className={`h-14 rounded-sm border border-border-strong ${classes}`} />
              <span className="text-xs text-text-muted">{name}</span>
            </div>
          ))}
        </div>
      </Demo>
      <Demo title={t("colors.categories")}>
        <div className="grid grid-cols-2 gap-3 sm:grid-cols-4">
          {CATEGORIES.map(([name, classes]) => (
            <div key={name} className={`rounded-sm px-3 py-2 text-sm font-semibold ${classes}`}>
              {name}
            </div>
          ))}
        </div>
      </Demo>
      <Demo>
        <div className="flex items-center gap-4">
          <Monogram />
          <Wordmark className="text-xl" />
        </div>
      </Demo>
    </Section>
  );
}

function Typography() {
  const t = useTranslations("ui.dev");
  return (
    <Section id="typography" title={t("sections.typography")}>
      <div className="flex flex-col gap-3">
        <p className="text-display font-semibold tabular-nums">{t("typography.clock")}</p>
        <p className="text-2xl font-semibold">{t("typography.key")}</p>
        <p className="text-xl font-semibold">{t("typography.pageTitle")}</p>
        <p className="text-lg font-semibold">{t("typography.panelTitle")}</p>
        <p className="text-md">{t("typography.body")}</p>
        <p className="text-sm">{t("typography.secondary")}</p>
        <p className="text-xs text-text-muted">{t("typography.meta")}</p>
        <p className="text-md tabular-nums">{t("typography.numbers")}</p>
        <p className="font-mono text-md">{t("typography.mono")}</p>
      </div>
    </Section>
  );
}

function Buttons() {
  const t = useTranslations("ui.dev.buttons");
  const section = useTranslations("ui.dev.sections");
  return (
    <Section id="buttons" title={section("buttons")}>
      <div className="flex flex-wrap items-center gap-3">
        <Button variant="primary">{t("primary")}</Button>
        <Button variant="secondary">{t("secondary")}</Button>
        <Button variant="ghost">{t("ghost")}</Button>
        <Button variant="danger">{t("danger")}</Button>
        <Button variant="primary" disabled>
          {t("disabled")}
        </Button>
        <Button variant="secondary" disabled>
          {t("disabled")}
        </Button>
      </div>
      <div className="flex flex-wrap items-center gap-3">
        <Button variant="primary" size="lg">
          {t("large")}
        </Button>
        <Button variant="secondary" size="lg">
          {t("secondary")}
        </Button>
        <IconButton label={t("iconLabel")}>
          <Icon icon={Settings} />
        </IconButton>
        <IconButton label={t("iconLabel")} variant="secondary">
          <Icon icon={Bell} />
        </IconButton>
        <a href="/dev/ui" className={buttonVariants({ variant: "secondary" })}>
          {t("linkLabel")}
        </a>
      </div>
      <Stepper
        className="max-w-sm"
        title={t("stepperTitle")}
        description={t("stepperDescription")}
        previousLabel={t("stepperPrevious")}
        nextLabel={t("stepperNext")}
        onPrevious={() => undefined}
        onNext={() => undefined}
        reset={{ label: t("stepperReset"), onClick: () => undefined }}
      />
    </Section>
  );
}

function Forms() {
  const t = useTranslations("ui.dev.forms");
  const section = useTranslations("ui.dev.sections");
  const [room, setRoom] = useState("room-2");
  const [cadence, setCadence] = useState("weekly");
  const [checked, setChecked] = useState(true);
  const [notify, setNotify] = useState(false);
  return (
    <Section id="forms" title={section("forms")}>
      <div className="grid gap-6 md:grid-cols-2">
        <FormField label={t("name")} help={t("nameHelp")} required>
          <Input placeholder={t("namePlaceholder")} defaultValue="" />
        </FormField>
        <FormField label={t("email")} error={t("emailError")}>
          <Input type="email" defaultValue="anna@flur" />
        </FormField>
        <FormField label={t("disabled")} disabled>
          <Input defaultValue={t("namePlaceholder")} />
        </FormField>
        <FormField label={t("note")} help={t("noteHelp")}>
          <Textarea />
        </FormField>
        <FormField label={t("room")}>
          <Select
            value={room}
            onValueChange={setRoom}
            placeholder={t("roomPlaceholder")}
            options={[
              { value: "room-1", label: t("roomOne") },
              { value: "room-2", label: t("roomTwo") },
              { value: "room-3", label: t("roomThree"), disabled: true },
            ]}
          />
        </FormField>
        <FormField label={t("room")}>
          <Select
            placeholder={t("roomPlaceholder")}
            options={[{ value: "room-1", label: t("roomOne") }]}
          />
        </FormField>
        <FormField label={t("date")}>
          <DatePicker defaultValue="2026-11-12" />
        </FormField>
        <FormField label={t("time")}>
          <TimeInput defaultValue="07:45" />
        </FormField>
        <FormField label={t("checkbox")} layout="inline">
          <Checkbox checked={checked} onCheckedChange={(value) => setChecked(value === true)} />
        </FormField>
        <FormField label={t("switch")} layout="inline">
          <Switch checked={notify} onCheckedChange={setNotify} />
        </FormField>
        <FormField label={t("radio")} layout="group">
          <RadioGroup
            value={cadence}
            onValueChange={setCadence}
            options={[
              { value: "weekly", label: t("weekly") },
              { value: "biweekly", label: t("biweekly") },
              { value: "monthly", label: t("monthly"), description: t("monthlyHelp") },
            ]}
          />
        </FormField>
      </div>
    </Section>
  );
}

function TabsDemo() {
  const t = useTranslations("ui.dev.tabs");
  const section = useTranslations("ui.dev.sections");
  return (
    <Section id="tabs" title={section("tabs")}>
      <Tabs defaultValue="form">
        <TabsList aria-label={t("label")}>
          <TabsTrigger value="form">{t("form")}</TabsTrigger>
          <TabsTrigger value="yaml">{t("yaml")}</TabsTrigger>
        </TabsList>
        <TabsContent value="form">
          <p className="text-md">{t("formBody")}</p>
        </TabsContent>
        <TabsContent value="yaml">
          <p className="font-mono text-md">{t("yamlBody")}</p>
        </TabsContent>
      </Tabs>
    </Section>
  );
}

function Panels() {
  const t = useTranslations("ui.dev.panels");
  const section = useTranslations("ui.dev.sections");
  const [selected, setSelected] = useState(false);
  return (
    <Section id="panels" title={section("panels")}>
      <div className="grid gap-6 md:grid-cols-2">
        <Panel
          title={t("title")}
          headingLevel={3}
          padding="none"
          action={<Button variant="secondary">{t("action")}</Button>}
        >
          <List aria-label={t("listLabel")}>
            <ListRow
              selected
              leading={<Initials name={t("rowOwn")} own decorative size="sm" />}
              trailing={t("rowOwnMeta")}
            >
              {t("rowOwn")}
            </ListRow>
            <ListRow trailing={t("rowPlainMeta")}>{t("rowPlain")}</ListRow>
            <ListRow
              secondary={t("rowSecondary")}
              trailing={<Badge tone="warning">{t("badgeOverdue")}</Badge>}
            >
              {t("rowOverdue")}
            </ListRow>
            <ListRow
              onSelect={() => setSelected((value) => !value)}
              selected={selected}
              trailing={t("rowInteractiveMeta")}
            >
              {t("rowInteractive")}
            </ListRow>
          </List>
        </Panel>
        <Panel title={t("collapsible")} headingLevel={3} collapsible>
          <p className="text-md">{t("rowPlain")}</p>
        </Panel>
        <Panel title={t("collapsed")} headingLevel={3} collapsible defaultCollapsed>
          <p className="text-md">{t("rowPlain")}</p>
        </Panel>
      </div>
      <div className="flex flex-wrap gap-3">
        <Badge tone="warning">{t("badgeDelayed")}</Badge>
        <Badge tone="danger">{t("badgeCancelled")}</Badge>
        <Badge tone="neutral">{t("badgeNeutral")}</Badge>
      </div>
    </Section>
  );
}

function Overlays() {
  const t = useTranslations("ui.dev.overlays");
  const section = useTranslations("ui.dev.sections");
  const { toast } = useToast();
  const [dialogOpen, setDialogOpen] = useState(false);
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [sheetOpen, setSheetOpen] = useState(false);
  return (
    <Section id="overlays" title={section("overlays")}>
      <div className="flex flex-wrap gap-3">
        <Button onClick={() => setDialogOpen(true)}>{t("openDialog")}</Button>
        <Button variant="danger" onClick={() => setConfirmOpen(true)}>
          {t("openConfirm")}
        </Button>
        <Button onClick={() => setSheetOpen(true)}>{t("openSheet")}</Button>
        <Button onClick={() => toast({ title: t("toastSaved") })}>{t("showToast")}</Button>
        <Button
          onClick={() =>
            toast({
              title: t("toastRemoved"),
              actionLabel: t("toastUndo"),
              onAction: () => toast({ title: t("toastSaved") }),
            })
          }
        >
          {t("showUndoToast")}
        </Button>
        <Button
          onClick={() =>
            toast({
              title: t("toastErrorTitle"),
              description: t("toastErrorBody"),
              tone: "danger",
            })
          }
        >
          {t("showErrorToast")}
        </Button>
      </div>
      <Dialog
        open={dialogOpen}
        onOpenChange={setDialogOpen}
        title={t("dialogTitle")}
        description={t("dialogDescription")}
        footer={
          <Button variant="primary" onClick={() => setDialogOpen(false)}>
            {t("send")}
          </Button>
        }
      >
        <p className="text-md">{t("dialogBody")}</p>
      </Dialog>
      <ConfirmDialog
        open={confirmOpen}
        onOpenChange={setConfirmOpen}
        title={t("confirmTitle")}
        description={t("confirmDescription")}
        destructive
        objectName={t("confirmObject")}
        confirmLabel={t("confirmAction")}
        onConfirm={() => {
          toast({ title: t("toastRemoved") });
        }}
      />
      <Sheet
        open={sheetOpen}
        onOpenChange={setSheetOpen}
        title={t("sheetTitle")}
        description={t("sheetDescription")}
        footer={
          <Button variant="primary" onClick={() => setSheetOpen(false)}>
            {t("send")}
          </Button>
        }
      >
        <p className="text-md">{t("sheetBody")}</p>
      </Sheet>
    </Section>
  );
}

function States() {
  const t = useTranslations("ui.dev.states");
  const section = useTranslations("ui.dev.sections");
  return (
    <Section id="states" title={section("states")}>
      <div className="grid gap-6 md:grid-cols-2">
        <Panel title={t("emptyTitle")} headingLevel={3}>
          <EmptyState
            message={t("empty")}
            action={<Button variant="secondary">{t("emptyAction")}</Button>}
          />
        </Panel>
        <Panel title={t("errorTitle")} headingLevel={3}>
          <ErrorState message={t("error")} onRetry={() => undefined} />
        </Panel>
        <Panel title={t("staleTitle")} headingLevel={3}>
          <div className="flex flex-col gap-3">
            <StaleNotice message={t("stale")} />
            <p className="text-md">{t("staleBody")}</p>
          </div>
        </Panel>
        <Panel title={t("loadingTitle")} headingLevel={3}>
          <div className="flex flex-col gap-4" aria-busy="true">
            <Skeleton className="h-6 w-1/2" />
            <SkeletonText lines={3} />
          </div>
        </Panel>
      </div>
    </Section>
  );
}

// The grid's real proportions (HomeScreen: four columns, `auto-rows-44`, 16 px gap), spans per size.
// Like the home screen: two columns on the phone (width 2 and more spans both), four from `sm`.
const SPAN_W = {
  1: "col-span-1",
  2: "col-span-2",
  3: "col-span-2 sm:col-span-3",
  4: "col-span-2 sm:col-span-4",
};
const SPAN_H = { 1: "row-span-1", 2: "row-span-2" } as const;
const SAMPLE_SIZES: TileSize[] = ["1x1", "2x1", "4x1", "1x2", "2x2", "4x2"];
// A figure-only tile (the clock): the figure alone at 1x1, with its facts from 2x1.
const FIGURE_ONLY_SIZES: TileSize[] = ["1x1", "2x1", "2x2"];
// Ordered groups (the calendar): today first, later days only with rows left over.
const CALENDAR_SIZES: TileSize[] = ["1x1", "2x1", "2x2"];

function TileFrame({ size, children }: { size: TileSize; children: ReactNode }) {
  const { w, h } = TILE_SIZES[size];
  const span = w as keyof typeof SPAN_W;
  return (
    <div
      className={cn(
        "min-w-0 overflow-hidden rounded-md border border-border bg-surface p-4",
        SPAN_W[span],
        SPAN_H[h],
      )}
    >
      <TileSizeProvider size={size}>{children}</TileSizeProvider>
    </div>
  );
}

function Tiles() {
  const t = useTranslations("ui.dev.tiles");
  const section = useTranslations("ui.dev.sections");
  const items = t.raw("items") as string[];
  const groups = t.raw("groups") as string[];
  const lines: TileLine[] = items.map((item, index) => ({
    key: item,
    primary: item,
    secondary: t("secondary"),
    trailing: index + 1,
    group: groups[index % groups.length],
  }));
  const figure = { value: items.length, caption: t("figureCaption") };
  const calendarGroups = t.raw("calendarGroups") as string[];
  const calendarEntries = t.raw("calendarEntries") as {
    group: number;
    lead?: string;
    primary: string;
    secondary?: string;
  }[];
  const calendarLines: TileLine[] = calendarEntries.map((entry) => ({
    key: entry.primary,
    lead: entry.lead,
    toggle:
      entry.group === 0 ? (
        <TileToggle checked={false} label={entry.primary} onToggle={() => {}} />
      ) : undefined,
    leadIsGroup: entry.group === 1,
    primary: entry.primary,
    secondary: entry.secondary,
    group: calendarGroups[entry.group],
  }));
  const today = calendarEntries.filter((entry) => entry.group === 0).length;
  return (
    <Section id="tiles" title={section("tiles")}>
      <div className="flex flex-col gap-6">
        <div className="grid grid-flow-row-dense auto-rows-44 grid-cols-2 gap-3 sm:grid-cols-4 sm:gap-4">
          {SAMPLE_SIZES.map((size) => (
            <TileFrame key={size} size={size}>
              <Tile
                label={t("labelSized", { size })}
                figure={figure}
                summary={t("summary", { count: items.length })}
                lines={lines}
              />
            </TileFrame>
          ))}
          {FIGURE_ONLY_SIZES.map((size) => (
            <TileFrame key={`clock-${size}`} size={size}>
              <Tile
                label={t("clock")}
                figure={{ value: t("clockTime"), caption: t("clockCaption") }}
                facts={[t("clockFact")]}
              />
            </TileFrame>
          ))}
          {CALENDAR_SIZES.map((size) => (
            <TileFrame key={`calendar-${size}`} size={size}>
              <Tile
                label={t("calendarSized", { size })}
                figure={{ value: today, caption: calendarGroups[0] }}
                summary={t("calendarSummary", { count: today })}
                lines={calendarLines}
                groupFill="order"
              />
            </TileFrame>
          ))}
          <TileFrame size="2x1">
            <Tile label={t("label")} loading />
          </TileFrame>
          <TileFrame size="2x1">
            <Tile label={t("label")} message={t("message")} />
          </TileFrame>
        </div>
      </div>
    </Section>
  );
}

function People() {
  const t = useTranslations("ui.dev.people");
  const section = useTranslations("ui.dev.sections");
  return (
    <Section id="people" title={section("people")}>
      <div className="flex flex-wrap items-center gap-3">
        <Initials name={t("anna")} size="sm" />
        <Initials name={t("anna")} />
        <Initials name={t("jean")} size="lg" />
        <Initials name={t("single")} />
        <Initials name={t("anna")} own />
      </div>
    </Section>
  );
}

function sortMembers(sort: DataTableSort): Member[] {
  const factor = sort.direction === "asc" ? 1 : -1;
  const key = sort.columnId === "joined" ? "joined" : "name";
  return [...MEMBERS].sort((a, b) => a[key].localeCompare(b[key]) * factor);
}

function Tables() {
  const t = useTranslations("ui.dev.table");
  const section = useTranslations("ui.dev.sections");
  const locale = useLocale();
  const format = useMemo(() => createFormatter({ locale, timeZone: "Europe/Berlin" }), [locale]);
  const [page, setPage] = useState(1);
  const [sort, setSort] = useState<DataTableSort>({ columnId: "name", direction: "asc" });
  // Demo stand-in for the server: slices and sorts here because the catalog has no backend.
  const rows = sortMembers(sort).slice((page - 1) * PAGE_SIZE, page * PAGE_SIZE);
  const columns = [
    {
      id: "name",
      header: t("name"),
      sortable: true,
      cell: (row: Member) => (
        <span className="flex items-center gap-3">
          <Initials name={row.name} size="sm" decorative />
          {row.name}
        </span>
      ),
    },
    {
      id: "role",
      header: t("role"),
      cell: (row: Member) =>
        row.role === "admin" ? <Badge tone="neutral">{t("admin")}</Badge> : t("member"),
    },
    {
      id: "joined",
      header: t("joined"),
      sortable: true,
      align: "end" as const,
      cell: (row: Member) =>
        format.date(row.joined, { day: "2-digit", month: "2-digit", year: "numeric" }),
    },
    {
      id: "actions",
      header: t("actions"),
      actions: true,
      align: "end" as const,
      cell: (row: Member) => (
        <IconButton label={t("edit", { name: row.name })}>
          <Icon icon={Pencil} />
        </IconButton>
      ),
    },
  ];
  const common = {
    columns,
    getRowId: (row: Member) => row.id,
    emptyMessage: t("empty"),
    errorMessage: t("error"),
  };
  return (
    <Section id="table" title={section("table")}>
      <DataTable
        {...common}
        label={t("label")}
        rows={rows}
        sort={sort}
        onSortChange={(next) => {
          setSort(next);
          setPage(1);
        }}
        pagination={{ page, pageSize: PAGE_SIZE, total: MEMBERS.length, onPageChange: setPage }}
      />
      <DataTable {...common} label={t("staleLabel")} rows={MEMBERS.slice(0, 2)} stale />
      <DataTable {...common} label={t("loadingLabel")} rows={undefined} loading />
      <DataTable
        {...common}
        label={t("emptyLabel")}
        rows={[]}
        emptyAction={<Button variant="secondary">{t("invite")}</Button>}
      />
      <DataTable
        {...common}
        label={t("errorLabel")}
        rows={undefined}
        error
        onRetry={() => undefined}
      />
    </Section>
  );
}

/** The shell navigation of three areas, from the real model: sidebar rows, phone tabs, "more" list. */
function Navigation() {
  const t = useTranslations();
  const tDev = useTranslations("ui.dev.nav");
  const section = useTranslations("ui.dev.sections");
  const areas = [
    {
      key: "flat",
      ctx: { pathname: "/t/wg/admin/members", slug: "wg", tenantAdmin: true, globalAdmin: true },
    },
    { key: "platform", ctx: { pathname: "/admin/audit", tenantAdmin: false, globalAdmin: true } },
  ] as const;
  const toItem = (link: NavLink): NavLinkItem => ({
    href: `/dev/ui#navigation${link.href}`,
    label: t(link.labelKey),
    icon: link.icon,
    current: link.current,
  });
  const toSections = (groups: NavGroup[]): NavSection[] =>
    groups.map((group) => ({
      title: group.titleKey ? t(group.titleKey) : undefined,
      items: group.links.map(toItem),
    }));
  return (
    <Section id="navigation" title={section("navigation")}>
      <PageHeader
        title={tDev("pageTitle")}
        description={tDev("pageDescription")}
        back={{ href: "/dev/ui#navigation", label: tDev("back") }}
        actions={<Button variant="primary">{tDev("pageAction")}</Button>}
      />
      {/* Shows itself only where installing is possible (iPhone, iPad, a browser install offer). */}
      <InstallHint />
      <div className="grid gap-6 md:grid-cols-2">
        {areas.map(({ key, ctx }) => {
          const model = navModel(ctx);
          return (
            <div key={key} className="flex flex-col gap-4">
              <div className="w-64 rounded-md border border-border bg-bg px-3 py-4">
                <NavGroups sections={toSections(model.sections)} variant="sidebar" />
              </div>
              <ul className="flex max-w-sm rounded-md border border-border bg-surface">
                {model.tabs.map((link) => (
                  <li key={link.href} className="min-w-0 flex-1">
                    <span className={tabClass(link.current)}>
                      <Icon icon={link.icon} />
                      <span className="max-w-full truncate">{t(link.labelKey)}</span>
                    </span>
                  </li>
                ))}
              </ul>
              <ul className="flex max-w-sm flex-wrap gap-2">
                {model.strip.map((link) => (
                  <li key={link.href}>
                    <span
                      aria-current={link.current ? "page" : undefined}
                      className={stripChipClass}
                    >
                      <Icon icon={link.icon} small />
                      {t(link.labelKey)}
                    </span>
                  </li>
                ))}
              </ul>
            </div>
          );
        })}
      </div>
    </Section>
  );
}

const SAMPLE_YAML = "show_seconds: true\n";

function CodeEditorDemo() {
  const t = useTranslations("ui.dev.code");
  const section = useTranslations("ui.dev.sections");
  const [value, setValue] = useState(SAMPLE_YAML);
  return (
    <Section id="code" title={section("code")}>
      <p className="text-sm text-text-muted">{t("note")}</p>
      <CodeEditor label={t("label")} value={value} onChange={setValue} className="h-40" />
    </Section>
  );
}

export function Catalog() {
  const t = useTranslations("ui.dev");
  return (
    <main className="mx-auto flex max-w-content flex-col gap-12 px-4 py-8 md:px-8">
      <div className="flex flex-col gap-4">
        <PageHeader title={t("title")} description={t("description")} />
        <ThemeControls />
      </div>
      <Colors />
      <Typography />
      <Buttons />
      <Forms />
      <TabsDemo />
      <Panels />
      <Overlays />
      <States />
      <Tiles />
      <People />
      <Tables />
      <Navigation />
      <CodeEditorDemo />
    </main>
  );
}
