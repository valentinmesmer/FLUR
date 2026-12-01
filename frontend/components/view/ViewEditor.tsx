// SPDX-License-Identifier: MIT
"use client";

import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Plus } from "lucide-react";
import { useTranslations } from "next-intl";
import { useState } from "react";
import {
  Button,
  ConfirmDialog,
  EmptyState,
  ErrorState,
  FormField,
  Icon,
  Select,
  Skeleton,
  SkeletonText,
  StaleNotice,
  TimeInput,
  useToast,
} from "@/components/ui";
import { api, unwrap } from "@/lib/api/client";
import { useErrorMessage } from "@/lib/api/use-error-message";
import { queryKeys } from "@/lib/realtime/keys";
import type { ModuleInstance, TileSize } from "@/module-sdk";
import { findModule } from "@/modules/registry";
import { LayoutCanvas } from "./LayoutCanvas";
import { LayoutList } from "./LayoutList";
import { type KioskSettings, useInstances, useTenantInfo, useView, type ViewItem } from "./queries";
import {
  addableInstances,
  addItem,
  applyLayout,
  cellsOf,
  isNewlyAvailable,
  layoutOf,
  moveInOrder,
  moveTo,
  type Placed,
  removeItem,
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

const DEFAULT_KIOSK: Required<KioskSettings> = {
  theme: "auto",
  dark_from: "22:00",
  dark_to: "06:00",
};

function sizesOfInstance(instance: ModuleInstance | undefined): TileSize[] {
  const module = instance ? findModule(instance.module_type) : undefined;
  return module ? sizesOf(module) : [];
}

function useTypeName() {
  const t = useTranslations();
  return (type: string) => {
    const key = `modules.${type}.meta.name`;
    return t.has(key) ? t(key) : type;
  };
}

/**
 * Edits a view: arrange widgets (from `sm` on the grid by drag and drop or keyboard, below as an
 * ordered list), add and remove instances and pick the size of each from the sizes its module offers;
 * the tenant view also edits the kiosk theme. One component for both view kinds (V5). Newly created instances are marked as new (V3, V6).
 */
export function ViewEditor({ tenantId, kind }: ViewEditorProps) {
  const t = useTranslations("views");
  const message = useErrorMessage();
  const { toast } = useToast();
  const queryClient = useQueryClient();
  const typeName = useTypeName();
  const scope = kind === "tenant" ? "tenant" : "me";
  const view = useView(tenantId, scope);
  const instances = useInstances(tenantId);
  const info = useTenantInfo(tenantId);
  const [draftItems, setDraftItems] = useState<ViewItem[] | null>(null);
  const [draftKiosk, setDraftKiosk] = useState<KioskSettings | null>(null);
  const [confirmReset, setConfirmReset] = useState(false);
  const [adding, setAdding] = useState(false);

  const save = useMutation({
    mutationFn: async () => {
      const items = draftItems ?? view.data?.document.items ?? [];
      const params = { params: { path: { tenant_id: tenantId } } };
      if (kind === "tenant") {
        const kiosk = { ...DEFAULT_KIOSK, ...(draftKiosk ?? view.data?.document.kiosk ?? {}) };
        return unwrap(
          await api.PUT("/api/v1/tenants/{tenant_id}/views/tenant", {
            ...params,
            body: { items, kiosk },
          }),
        );
      }
      return unwrap(
        await api.PUT("/api/v1/tenants/{tenant_id}/views/me", { ...params, body: { items } }),
      );
    },
    onSuccess: () => {
      setDraftItems(null);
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
        await api.DELETE("/api/v1/tenants/{tenant_id}/views/me", {
          params: { path: { tenant_id: tenantId } },
        }),
      ),
    onSuccess: () => {
      setDraftItems(null);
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
  if (!view.data || !instances.data) {
    return (
      <div aria-busy="true" className="flex flex-col gap-4">
        <Skeleton className="h-16" />
        <SkeletonText lines={3} />
      </div>
    );
  }

  const items = draftItems ?? view.data.document.items ?? [];
  const kiosk = { ...DEFAULT_KIOSK, ...(draftKiosk ?? view.data.document.kiosk ?? {}) };
  const byId = new Map(instances.data.map((instance) => [instance.id, instance]));
  const available = addableInstances(instances.data, items);
  const dirty = draftItems !== null || draftKiosk !== null;
  const newIds = new Set(
    available
      .filter((instance) => isNewlyAvailable(instance, view.data.updated_at))
      .map((instance) => instance.id),
  );

  const placed = layoutOf(
    items.map((item) => ({
      id: item.instance_id,
      size: shownSize(item, byId.get(item.instance_id)),
      col: item.col,
      row: item.row,
    })),
  );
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
      sizes: sizesOfInstance(instance),
    };
  });

  const commit = (layout: readonly Placed[]) => setDraftItems(applyLayout(items, layout));
  const resize = (id: string, size: TileSize) => commit(resizeTo(placed, id, size));
  const remove = (id: string) =>
    setDraftItems(
      applyLayout(
        removeItem(items, id),
        placed.filter((widget) => widget.id !== id),
      ),
    );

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
            <p className="hidden text-md text-text-muted sm:block">{t("itemsHint")}</p>
            <p className="text-md text-text-muted sm:hidden">{t(`phoneHint.${kind}`)}</p>
          </div>
          <Button
            variant="secondary"
            disabled={available.length === 0}
            onClick={() => setAdding(true)}
          >
            <Icon icon={Plus} />
            {t("addWidget")}
          </Button>
        </div>
        {items.length === 0 ? (
          <EmptyState message={t("itemsEmpty")} />
        ) : (
          <>
            <div className="hidden sm:block">
              <LayoutCanvas
                label={t("gridLabel")}
                widgets={widgets}
                tenantId={tenantId}
                timeZone={info.data?.timezone}
                onMove={(id, col, row) => commit(moveTo(placed, id, col, row))}
                onResize={resize}
                onRemove={remove}
              />
            </div>
            <div className="sm:hidden">
              <LayoutList
                label={t("listLabel")}
                widgets={widgets}
                onStep={(id, step) => commit(moveInOrder(placed, id, step))}
                onResize={resize}
                onRemove={remove}
              />
            </div>
          </>
        )}
      </section>

      <WidgetGallery
        open={adding}
        onOpenChange={setAdding}
        instances={available}
        newIds={newIds}
        typeName={typeName}
        onAdd={(instance, size) => {
          const next = addItem(items, instance.id, size);
          setDraftItems(
            applyLayout(
              next,
              layoutOf(
                next.map((item) => ({
                  id: item.instance_id,
                  size: shownSize(item, byId.get(item.instance_id)),
                  col: item.col,
                  row: item.row,
                })),
              ),
            ),
          );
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
        <Button variant="primary" disabled={!dirty || save.isPending} onClick={() => save.mutate()}>
          {t("save")}
        </Button>
        {dirty ? (
          <Button
            variant="ghost"
            onClick={() => {
              setDraftItems(null);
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
