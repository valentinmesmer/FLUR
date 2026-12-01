// SPDX-License-Identifier: MIT
"use client";

import * as PopoverPrimitive from "@radix-ui/react-popover";
import { CalendarDays, ChevronLeft, ChevronRight } from "lucide-react";
import { useLocale, useTranslations } from "next-intl";
import { type ComponentProps, useEffect, useMemo, useRef, useState } from "react";
import { cn } from "./cn";
import { useFieldControl } from "./form-field";
import { Icon } from "./icon";
import { IconButton } from "./icon-button";

const ISO_DAY = /^(\d{4})-(\d{2})-(\d{2})$/;

interface Day {
  year: number;
  /** 1–12. */
  month: number;
  day: number;
}

function parseDay(value: string | undefined): Day | null {
  const match = value ? ISO_DAY.exec(value) : null;
  if (!match) return null;
  const [year, month, day] = [Number(match[1]), Number(match[2]), Number(match[3])];
  const date = new Date(Date.UTC(year, month - 1, day));
  const valid =
    date.getUTCFullYear() === year && date.getUTCMonth() === month - 1 && date.getUTCDate() === day;
  return valid ? { year, month, day } : null;
}

function toIso({ year, month, day }: Day): string {
  return `${String(year).padStart(4, "0")}-${String(month).padStart(2, "0")}-${String(day).padStart(2, "0")}`;
}

function todayDay(): Day {
  const now = new Date();
  return { year: now.getFullYear(), month: now.getMonth() + 1, day: now.getDate() };
}

/** Cells of one month, Monday first; `day: null` pads the leading weekday offset. */
function monthCells(year: number, month: number): { key: string; day: number | null }[] {
  const offset = (new Date(Date.UTC(year, month - 1, 1)).getUTCDay() + 6) % 7;
  const length = new Date(Date.UTC(year, month, 0)).getUTCDate();
  return [
    ...Array.from({ length: offset }, (_, i) => ({ key: `pad-${i}`, day: null })),
    ...Array.from({ length }, (_, i) => ({ key: `day-${i + 1}`, day: i + 1 })),
  ];
}

export interface DatePickerProps
  extends Omit<ComponentProps<"button">, "value" | "defaultValue" | "onChange" | "type"> {
  /** `YYYY-MM-DD`; empty string means no date. */
  value?: string;
  defaultValue?: string;
  onValueChange?: (value: string) => void;
  /** Earliest / latest selectable day (`YYYY-MM-DD`), e.g. `max={today}` for a birth date. */
  min?: string;
  max?: string;
  /** Show a "remove date" action. Use for optional dates. */
  clearable?: boolean;
  placeholder?: string;
}

/**
 * Date field: shows the day in the locale's format and opens a calendar popover. It starts
 * empty unless a value is given and opens on today (or the month of `value`). Inside a
 * `FormField` it takes id and ARIA state from the field.
 */
export function DatePicker({
  value,
  defaultValue = "",
  onValueChange,
  min,
  max,
  clearable = false,
  placeholder,
  className,
  disabled,
  ...props
}: DatePickerProps) {
  const t = useTranslations("ui.datePicker");
  const locale = useLocale();
  const field = useFieldControl();
  const [inner, setInner] = useState(defaultValue);
  const current = value ?? inner;
  const selected = parseDay(current);
  const [open, setOpen] = useState(false);

  const pick = (next: string) => {
    if (value === undefined) setInner(next);
    onValueChange?.(next);
    setOpen(false);
  };

  const label = selected
    ? new Intl.DateTimeFormat(locale, { dateStyle: "medium" }).format(
        new Date(selected.year, selected.month - 1, selected.day),
      )
    : null;

  return (
    <PopoverPrimitive.Root open={open} onOpenChange={setOpen}>
      <PopoverPrimitive.Trigger asChild>
        <button
          type="button"
          {...field}
          {...props}
          disabled={disabled ?? field.disabled}
          className={cn(
            "flex h-control w-full items-center justify-between gap-2 rounded-sm border border-border-strong bg-surface px-3 text-left text-md tabular-nums aria-invalid:border-2 aria-invalid:border-danger disabled:bg-surface-sunken disabled:text-text-muted",
            label ? "text-text" : "text-text-muted",
            className,
          )}
        >
          <span>{label ?? placeholder ?? t("placeholder")}</span>
          <Icon icon={CalendarDays} />
        </button>
      </PopoverPrimitive.Trigger>
      <PopoverPrimitive.Portal>
        <PopoverPrimitive.Content
          align="start"
          sideOffset={4}
          className="z-50 w-72 rounded-md border border-border bg-surface p-3 text-text shadow-overlay animate-fade-in"
        >
          <Calendar
            selected={selected}
            min={parseDay(min)}
            max={parseDay(max)}
            locale={locale}
            onPick={(day) => pick(toIso(day))}
            onClear={clearable && selected ? () => pick("") : undefined}
          />
        </PopoverPrimitive.Content>
      </PopoverPrimitive.Portal>
    </PopoverPrimitive.Root>
  );
}

function before(a: Day, b: Day): boolean {
  return a.year !== b.year
    ? a.year < b.year
    : a.month !== b.month
      ? a.month < b.month
      : a.day < b.day;
}

interface CalendarProps {
  selected: Day | null;
  min: Day | null;
  max: Day | null;
  locale: string;
  onPick: (day: Day) => void;
  onClear?: () => void;
}

function Calendar({ selected, min, max, locale, onPick, onClear }: CalendarProps) {
  const t = useTranslations("ui.datePicker");
  const today = useMemo(todayDay, []);
  const start = selected ?? (max && before(max, today) ? max : today);
  const [view, setView] = useState({ year: start.year, month: start.month });
  const [choosingYear, setChoosingYear] = useState(false);

  const monthLabel = new Intl.DateTimeFormat(locale, { month: "long" }).format(
    new Date(view.year, view.month - 1, 1),
  );
  const weekdays = useMemo(() => {
    const format = new Intl.DateTimeFormat(locale, { weekday: "short" });
    // 2024-01-01 was a Monday.
    return Array.from({ length: 7 }, (_, i) => format.format(new Date(2024, 0, 1 + i)));
  }, [locale]);

  const firstYear = min?.year ?? today.year - 110;
  const lastYear = max?.year ?? today.year + 10;
  const shift = (delta: number) => {
    const index = view.year * 12 + (view.month - 1) + delta;
    setView({ year: Math.floor(index / 12), month: (index % 12) + 1 });
  };
  const canPrev = !min || view.year * 12 + view.month - 1 > min.year * 12 + min.month - 1;
  const canNext = !max || view.year * 12 + view.month - 1 < max.year * 12 + max.month - 1;

  return (
    <div className="flex flex-col gap-2">
      <div className="flex items-center justify-between gap-1">
        <IconButton label={t("previousMonth")} onClick={() => shift(-1)} disabled={!canPrev}>
          <Icon icon={ChevronLeft} />
        </IconButton>
        <button
          type="button"
          aria-label={t("chooseYear")}
          aria-expanded={choosingYear}
          onClick={() => setChoosingYear((v) => !v)}
          className="min-h-control rounded-sm px-2 text-md font-semibold capitalize tabular-nums hover:bg-accent-soft"
        >
          {monthLabel} {view.year}
        </button>
        <IconButton label={t("nextMonth")} onClick={() => shift(1)} disabled={!canNext}>
          <Icon icon={ChevronRight} />
        </IconButton>
      </div>
      {choosingYear ? (
        <YearList
          current={view.year}
          first={firstYear}
          last={lastYear}
          onPick={(year) => {
            setView((v) => ({ ...v, year }));
            setChoosingYear(false);
          }}
        />
      ) : (
        <div className="grid grid-cols-7 gap-1 text-center">
          {weekdays.map((name) => (
            <span key={name} className="py-1 text-sm text-text-muted">
              {name}
            </span>
          ))}
          {monthCells(view.year, view.month).map(({ key, day }) => {
            if (day === null) return <span key={key} />;
            const date: Day = { year: view.year, month: view.month, day };
            const isSelected =
              selected?.year === date.year && selected.month === date.month && selected.day === day;
            const isToday =
              today.year === date.year && today.month === date.month && today.day === day;
            const blocked = (min && before(date, min)) || (max && before(max, date));
            return (
              <button
                key={key}
                type="button"
                disabled={!!blocked}
                aria-pressed={isSelected}
                onClick={() => onPick(date)}
                className={cn(
                  "flex size-9 items-center justify-center rounded-sm text-md tabular-nums hover:bg-accent-soft disabled:text-text-muted disabled:opacity-50 disabled:hover:bg-transparent",
                  isToday && !isSelected && "font-semibold text-accent",
                  isSelected && "bg-accent font-semibold text-accent-contrast hover:bg-accent",
                )}
              >
                {day}
              </button>
            );
          })}
        </div>
      )}
      {onClear ? (
        <button
          type="button"
          onClick={onClear}
          className="min-h-control self-start rounded-sm px-2 text-md text-text-muted hover:bg-accent-soft"
        >
          {t("clear")}
        </button>
      ) : null}
    </div>
  );
}

function YearList({
  current,
  first,
  last,
  onPick,
}: {
  current: number;
  first: number;
  last: number;
  onPick: (year: number) => void;
}) {
  const currentRef = useRef<HTMLButtonElement>(null);
  useEffect(() => currentRef.current?.scrollIntoView({ block: "center" }), []);
  const years = Array.from({ length: last - first + 1 }, (_, i) => last - i);
  return (
    <div className="grid max-h-64 grid-cols-3 gap-1 overflow-y-auto">
      {years.map((year) => (
        <button
          key={year}
          ref={year === current ? currentRef : undefined}
          type="button"
          aria-pressed={year === current}
          onClick={() => onPick(year)}
          className={cn(
            "min-h-control rounded-sm text-md tabular-nums hover:bg-accent-soft",
            year === current && "bg-accent font-semibold text-accent-contrast hover:bg-accent",
          )}
        >
          {year}
        </button>
      ))}
    </div>
  );
}
