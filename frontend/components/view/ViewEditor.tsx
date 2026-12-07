// SPDX-License-Identifier: MIT
"use client";

import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Plus } from "lucide-react";
import { useTranslations } from "next-intl";
import { useState } from "react";
import {
  Button,
  ConfirmDialog,
  cn,
  EmptyState,
  ErrorState,
  FormField,
  Icon,
  Select,
  Skeleton,
  SkeletonText,
  StaleNotice,
  Tabs,
  TabsList,
  TabsTrigger,
  TimeInput,
  useToast,
} from "@/components/ui";
import { api, unwrap } from "@/lib/api/client";
import { useErrorMessage } from "@/lib/api/use-error-message";
import { queryKeys } from "@/lib/realtime/keys";
import type { ModuleInstance, TileSize } from "@/module-sdk";
import { findModule } from "@/modules/registry";
import { LayoutCanvas } from "./LayoutCanvas";
import {
  type KioskSettings,
  type Layout,
  useInstances,
  useTenantInfo,
  useView,
  type ViewItem,
} from "./queries";
import { useDeviceLayout } from "./use-layout";
import {
  addableInstances,
  COLUMNS,
  cellsOf,
  isNewlyAvailable,
  itemsAt,
  itemsOf,
  layoutOf,
  moveTo,
  type Placed,
  resizeTo,
  shownSize,
  sizesOf,
} from "./view-model";
import { WidgetGallery } from "./WidgetGallery";

export type ViewKind = "tenant" | "personal";

export interface ViewEditorProps {
  tenantId: string;
  /** `tenant`: Admin -> View incl. kiosk settings; `personal`: "customize view" (users only). */
  kind: ViewKind;
}

/** The width the editor is shown in; a viewing aid only, not part of the document. */
const PREVIEW_FRAMES = {
  full: "",
  landscape: "max-w-5xl",
  portrait: "max-w-3xl",
} as const;
type PreviewFormat = keyof typeof PREVIEW_FRAMES;

const DEFAULT_KIOSK: Required<KioskSettings> = {
  theme: "auto",
  dark_from: "22:00",
  dark_to: "06:00",
};

function sizesOfInstance(instance: ModuleInstance | undefined, columns: number): TileSize[] {
  const module = instance ? findModule(instance.module_type) : undefined;
  return module ? sizesOf(module, columns) : [];
}

function useTypeName() {
  const t = useTranslations();
  return (type: string) => {
    const key = `modules.${type}.meta.name`;
    return t.has(key) ? t(key) : type;
  };
}

/**
 * Edits a view: arrange widgets on the grid of the layout (drag and drop, a long press on touch, or
 * the keyboard), add and remove instances and pick the size of each from the sizes its module
 * offers; the tenant view also edits the kiosk theme. A personal view is edited for the layout of
 * the device in hand (phone or desktop), the tenant view for the kiosk. One component for both
 * view kinds (V5). Newly created instances are marked as new (V3, V6).
 */
export function ViewEditor({ tenantId, kind }: ViewEditorProps) {
  const t = useTranslations("views");
  const message = useErrorMessage();
  const { toast } = useToast();
  const queryClient = useQueryClient();
  const typeName = useTypeName();
  const scope = kind === "tenant" ? "tenant" : "me";
  const device = useDeviceLayout();
  const instances = useInstances(tenantId);
  const info = useTenantInfo(tenantId);
  // The layout of an unsaved draft stays, also if the window changes its class meanwhile.
  const [draft, setDraft] = useState<{ layout: Layout; items: ViewItem[] } | null>(null);
  const [draftKiosk, setDraftKiosk] = useState<KioskSettings | null>(null);
  const [confirmReset, setConfirmReset] = useState(false);
  const [adding, setAdding] = useState(false);
  const [format, setFormat] = useState<PreviewFormat>("portrait");
  const layout: Layout | null = kind === "tenant" ? "kiosk" : (draft?.layout ?? device);
  const columns = layout ? COLUMNS[layout] : 0;
  const view = useView(tenantId, scope, layout);

  const save = useMutation({
    mutationFn: async (items: ViewItem[]) => {
      const path = { tenant_id: tenantId, layout: layout as Layout };
      if (kind === "tenant") {
        const kiosk = { ...DEFAULT_KIOSK, ...(draftKiosk ?? view.data?.document.kiosk ?? {}) };
        return unwrap(
          await api.PUT("/api/v1/tenants/{tenant_id}/views/tenant/{layout}", {
            params: { path },
            body: { items, kiosk },
          }),
        );
      }
      return unwrap(
        await api.PUT("/api/v1/tenants/{tenant_id}/views/me/{layout}", {
          params: { path },
          body: { items },
        }),
      );
    },
    onSuccess: () => {
      setDraft(null);
      setDraftKiosk(null);
      void queryClient.invalidateQueries({ queryKey: queryKeys.views(tenantId) });
      toast({ title: t("saved") });
    },
    onError: (error) =>
      toast({ title: t("saveFailed"), description: message(error), tone: "danger" }),
  });

  const reset = useMutation({
    mutationFn: async () =>
      unwrap(
        await api.DELETE("/api/v1/tenants/{tenant_id}/views/me/{layout}", {
          params: { path: { tenant_id: tenantId, layout: layout as Layout } },
        }),
      ),
    onSuccess: () => {
      setDraft(null);
      void queryClient.invalidateQueries({ queryKey: queryKeys.views(tenantId) });
      toast({ title: t("resetDone") });
    },
    onError: (error) => {
      toast({ title: t("resetFailed"), description: message(error), tone: "danger" });
      throw error;
    },
  });

  if ((view.isError && !view.data) || (instances.isError && !instances.data)) {
    const error = view.isError ? view.error : instances.error;
    return (
      <ErrorState
        message={message(error)}
        onRetry={() => {
          void view.refetch();
          void instances.refetch();
        }}
      />
    );
  }
  if (!layout || !view.data || !instances.data) {
    return (
      <div aria-busy="true" className="flex flex-col gap-4">
        <Skeleton className="h-16" />
        <SkeletonText lines={3} />
      </div>
    );
  }

  const items =
    draft?.items ??
    itemsAt(view.data.document.items ?? [], view.data.layout, columns, instances.data);
  const kiosk = { ...DEFAULT_KIOSK, ...(draftKiosk ?? view.data.document.kiosk ?? {}) };
  const byId = new Map(instances.data.map((instance) => [instance.id, instance]));
  const available = addableInstances(instances.data, items);
  const dirty = draft !== null || draftKiosk !== null;
  const newIds = new Set(
    available
      .filter((instance) => isNewlyAvailable(instance, view.data.updated_at))
      .map((instance) => instance.id),
  );

  const slotsOf = (list: readonly ViewItem[]) =>
    list.map((item) => ({
      id: item.instance_id,
      size: shownSize(item, byId.get(item.instance_id)),
      col: item.col,
      row: item.row,
    }));
  const placed = layoutOf(slotsOf(items), columns);
  const widgets = placed.map((widget) => {
    const instance = byId.get(widget.id);
    return {
      placed: widget,
      cell: cellsOf(
        items.filter((item) => item.instance_id === widget.id),
        instances.data,
        view.data.skipped,
      )[0],
      name: instance?.name ?? widget.id,
      sizes: sizesOfInstance(instance, columns),
    };
  });

  const commit = (layoutPlaced: readonly Placed[]) =>
    setDraft({ layout, items: itemsOf(layoutPlaced) });
  const resize = (id: string, size: TileSize) => commit(resizeTo(placed, columns, id, size));
  const remove = (id: string) => commit(placed.filter((widget) => widget.id !== id));

  return (
    <div className="flex flex-col gap-6">
      {instances.isRefetchError || view.isRefetchError ? <StaleNotice /> : null}
      {kind === "personal" ? (
        <p className="text-md text-text-muted">
          {view.data.source === "personal"
            ? t("personalSourcePersonal")
            : t("personalSourceTenant")}
        </p>
      ) : null}

      <section aria-labelledby="view-items" className="flex flex-col gap-3">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex flex-col gap-1">
            <h2 id="view-items" className="text-lg font-semibold text-text">
              {t("itemsTitle")}
            </h2>
            <p className="text-md text-text-muted">{t("itemsHint")}</p>
            {kind === "personal" ? (
              <p className="text-md text-text-muted">{t(`editing.${layout}`)}</p>
            ) : null}
          </div>
          <div className="flex flex-wrap items-center gap-3">
            {kind === "tenant" && items.length > 0 ? (
              <Tabs
                value={format}
                onValueChange={(value) => setFormat(value as PreviewFormat)}
                className="hidden sm:block"
              >
                <TabsList aria-label={t("preview.label")}>
                  {(Object.keys(PREVIEW_FRAMES) as PreviewFormat[]).map((value) => (
                    <TabsTrigger key={value} value={value} className="min-h-8 px-3 text-sm">
                      {t(`preview.${value}`)}
                    </TabsTrigger>
                  ))}
                </TabsList>
              </Tabs>
            ) : null}
            <Button
              variant="secondary"
              disabled={available.length === 0}
              onClick={() => setAdding(true)}
            >
              <Icon icon={Plus} />
              {t("addWidget")}
            </Button>
          </div>
        </div>
        {items.length === 0 ? (
          <EmptyState message={t("itemsEmpty")} />
        ) : (
          <div className={cn("mx-auto w-full", kind === "tenant" && PREVIEW_FRAMES[format])}>
            <LayoutCanvas
              label={t("gridLabel")}
              widgets={widgets}
              columns={columns}
              tenantId={tenantId}
              timeZone={info.data?.timezone}
              onMove={(id, col, row) => commit(moveTo(placed, columns, id, col, row))}
              onResize={resize}
              onRemove={remove}
            />
          </div>
        )}
      </section>

      <WidgetGallery
        open={adding}
        onOpenChange={setAdding}
        instances={available}
        newIds={newIds}
        columns={columns}
        typeName={typeName}
        onAdd={(instance, size) => {
          commit(layoutOf([...slotsOf(items), { id: instance.id, size }], columns));
          setAdding(false);
        }}
      />

      {kind === "tenant" ? (
        <section aria-labelledby="view-kiosk" className="flex flex-col gap-3">
          <h2 id="view-kiosk" className="text-lg font-semibold text-text">
            {t("kiosk.title")}
          </h2>
          <p className="text-md text-text-muted">{t("kiosk.description")}</p>
          <div className="grid max-w-detail grid-cols-1 gap-4 sm:grid-cols-3">
            <FormField label={t("kiosk.theme")}>
              <Select
                value={kiosk.theme}
                options={[
                  { value: "auto", label: t("kiosk.themes.auto") },
                  { value: "light", label: t("kiosk.themes.light") },
                  { value: "dark", label: t("kiosk.themes.dark") },
                ]}
                onValueChange={(theme) =>
                  setDraftKiosk({ ...kiosk, theme: theme as KioskSettings["theme"] })
                }
              />
            </FormField>
            <FormField label={t("kiosk.darkFrom")} help={t("kiosk.darkHelp")}>
              <TimeInput
                value={kiosk.dark_from}
                onChange={(event) => setDraftKiosk({ ...kiosk, dark_from: event.target.value })}
              />
            </FormField>
            <FormField label={t("kiosk.darkTo")}>
              <TimeInput
                value={kiosk.dark_to}
                onChange={(event) => setDraftKiosk({ ...kiosk, dark_to: event.target.value })}
              />
            </FormField>
          </div>
        </section>
      ) : null}

      <div className="flex flex-col gap-3 sm:flex-row sm:flex-wrap sm:items-center">
        <Button
          variant="primary"
          disabled={!dirty || save.isPending}
          onClick={() => save.mutate(items)}
        >
          {t("save")}
        </Button>
        {dirty ? (
          <Button
            variant="ghost"
            onClick={() => {
              setDraft(null);
              setDraftKiosk(null);
            }}
          >
            {t("discard")}
          </Button>
        ) : null}
        {kind === "personal" && view.data.source === "personal" ? (
          <Button variant="secondary" onClick={() => setConfirmReset(true)}>
            {t("reset")}
          </Button>
        ) : null}
      </div>

      <ConfirmDialog
        open={confirmReset}
        onOpenChange={setConfirmReset}
        title={t("resetConfirm.title")}
        description={t("resetConfirm.description")}
        confirmLabel={t("resetConfirm.confirm")}
        onConfirm={() => reset.mutateAsync().then(() => undefined)}
      />
    </div>
  );
}
