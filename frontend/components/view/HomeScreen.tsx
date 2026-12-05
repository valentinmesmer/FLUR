// SPDX-License-Identifier: MIT
"use client";

import { ArrowLeft } from "lucide-react";
import Link from "next/link";
import { useTranslations } from "next-intl";
import { type CSSProperties, type ReactNode, useCallback, useState } from "react";
import { DefaultTile } from "@/components/kiosk/DefaultTile";
import { TileBoundary } from "@/components/kiosk/TileBoundary";
import { useIdleReset } from "@/components/kiosk/use-idle-reset";
import { Button, cn, Icon, PanelHostTitle, Skeleton, TileSizeProvider } from "@/components/ui";
import { type ActorKind, ModuleHost, type ModuleInstance } from "@/module-sdk";
import type { ViewItem } from "./queries";
import { type Cell, cellsOf, layoutOf, type Placed } from "./view-model";
import { WidgetBoundary } from "./WidgetBoundary";

/**
 * Placement of a widget. Below `sm` the grid has two columns: a widget one cell wide takes one,
 * wider ones both (two rows high where the size is), in reading order of the layout; from `sm` it
 * stands where the layout put it on the four-column grid.
 */
export function placementStyle(placed: Placed): CSSProperties {
  return {
    "--c": placed.col + 1,
    "--r": placed.row + 1,
    "--w": placed.w,
    "--h": placed.h,
  } as CSSProperties;
}

export interface HomeScreenProps {
  tenantId: string;
  /** Who operates the screen; widgets know it through the module SDK. */
  actorKind: ActorKind;
  /** IANA zone of the flat; widgets format times in it. */
  timeZone?: string;
  items: readonly ViewItem[];
  instances: readonly ModuleInstance[];
  /** Ids the API reports as skipped (disabled or unavailable instances); they stay in the document. */
  skipped?: readonly string[];
  /** Shown when nothing is left to render. */
  empty: ReactNode;
  /**
   * Where a widget opens, as a link (the dashboard: every module has its own URL). Without it a tap
   * opens the module's detail view in place of the grid.
   */
  hrefFor?: (instanceId: string) => string;
  /** Go back to the grid after a minute without touch (the kiosk; in-place open only). */
  idleReset?: boolean;
}

/**
 * The home screen of dashboard and kiosk: widgets in the sizes the view chose, like a phone's home
 * screen. Each size shows its own level of detail; a tap opens the module's detail view, as a link
 * (`hrefFor`) or in place.
 */
export function HomeScreen({
  tenantId,
  actorKind,
  timeZone,
  items,
  instances,
  skipped,
  empty,
  hrefFor,
  idleReset = false,
}: HomeScreenProps) {
  const t = useTranslations("views.home");
  const [openId, setOpenId] = useState<string | null>(null);
  const close = useCallback(() => setOpenId(null), []);
  useIdleReset(idleReset && openId !== null, close);
  const cells = cellsOf(items, instances, skipped);
  const placed = layoutOf(
    cells.map((cell) => ({
      id: cell.instance.id,
      size: cell.size,
      col: cell.col,
      row: cell.row,
    })),
  ).sort((a, b) => a.row - b.row || a.col - b.col);
  const opened = cells.find((cell) => cell.instance.id === openId);

  if (opened && !hrefFor) {
    const { Widget } = opened.module;
    return (
      <section aria-labelledby="open-module-title" className="flex w-full min-w-0 flex-col gap-4">
        <div className="flex flex-col items-start gap-2">
          <Button variant="secondary" onClick={close}>
            <Icon icon={ArrowLeft} />
            {t("back")}
          </Button>
          <h1 id="open-module-title" className="text-xl font-semibold text-text">
            {opened.instance.name}
          </h1>
        </div>
        <WidgetBoundary name={opened.instance.name}>
          <ModuleHost
            tenantId={tenantId}
            actorKind={actorKind}
            timeZone={timeZone}
            moduleType={opened.module.type}
          >
            <PanelHostTitle value={opened.instance.name}>
              <Widget instance={opened.instance} />
            </PanelHostTitle>
          </ModuleHost>
        </WidgetBoundary>
      </section>
    );
  }
  if (cells.length === 0) return <>{empty}</>;
  return (
    <ul className="grid auto-rows-44 grid-flow-row-dense grid-cols-2 gap-3 sm:grid-cols-4 sm:gap-4">
      {placed.map((widget) => {
        const cell = cells.find((candidate) => candidate.instance.id === widget.id);
        if (!cell) return null;
        return (
          <li
            key={widget.id}
            style={placementStyle(widget)}
            className={cn(
              "min-w-0 placed",
              widget.w >= 2 && "max-sm:col-span-2",
              widget.h === 2 && "row-span-2",
            )}
          >
            <WidgetButton
              cell={cell}
              tenantId={tenantId}
              actorKind={actorKind}
              timeZone={timeZone}
              label={t("open", { name: cell.instance.name })}
              href={hrefFor?.(cell.instance.id)}
              onOpen={() => setOpenId(cell.instance.id)}
            />
          </li>
        );
      })}
    </ul>
  );
}

/** The content of a widget in its size: the module's tile (the size reaches it through context), with a generic one as fallback. */
export function TileContent({
  cell,
  tenantId,
  actorKind,
  timeZone,
}: {
  cell: Cell;
  tenantId: string;
  actorKind: ActorKind;
  timeZone?: string;
}) {
  const { Tile } = cell.module;
  return (
    <TileSizeProvider size={cell.size}>
      <TileBoundary fallback={<DefaultTile instance={cell.instance} />}>
        <ModuleHost
          tenantId={tenantId}
          actorKind={actorKind}
          timeZone={timeZone}
          moduleType={cell.module.type}
        >
          <Tile instance={cell.instance} />
        </ModuleHost>
      </TileBoundary>
    </TileSizeProvider>
  );
}

function WidgetButton({
  cell,
  tenantId,
  actorKind,
  timeZone,
  label,
  href,
  onOpen,
}: {
  cell: Cell;
  tenantId: string;
  actorKind: ActorKind;
  timeZone?: string;
  label: string;
  href?: string;
  onOpen: () => void;
}) {
  // The opening control lies under the content instead of around it, so a tile's own toggles
  // (TL17) are not nested inside it; the content lets every other tap through.
  const className =
    "absolute inset-0 rounded-md transition-colors hover:bg-surface-sunken active:bg-surface-sunken focus-visible:-outline-offset-2";
  return (
    <div className="relative flex h-full w-full flex-col overflow-hidden rounded-md border border-border bg-surface text-left text-text">
      {href ? (
        <Link href={href} aria-label={label} className={className} />
      ) : (
        <button type="button" aria-label={label} onClick={onOpen} className={className} />
      )}
      <div className="pointer-events-none relative min-h-0 flex-1 p-4">
        <TileContent cell={cell} tenantId={tenantId} actorKind={actorKind} timeZone={timeZone} />
      </div>
    </div>
  );
}

/** The loading state of the home screen: a grid shaped like a real one (medium, two small, large). */
export function HomeSkeleton() {
  return (
    <div
      aria-busy="true"
      className="grid auto-rows-44 grid-flow-row-dense grid-cols-2 gap-3 sm:grid-cols-4 sm:gap-4"
    >
      <Skeleton className="col-span-2 h-full" />
      <Skeleton className="h-full" />
      <Skeleton className="h-full" />
      <Skeleton className="col-span-2 row-span-2 h-full" />
    </div>
  );
}
