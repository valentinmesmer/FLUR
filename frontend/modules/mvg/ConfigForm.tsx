// SPDX-License-Identifier: MIT
"use client";

import { Check } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import {
  Button,
  Checkbox,
  FormField,
  Icon,
  Input,
  List,
  ListRow,
  RadioGroup,
} from "@/components/ui";
import {
  ApiError,
  type ApiSchemas,
  type ConfigFormProps,
  useModuleErrorMessage,
  useModuleTranslations,
} from "@/module-sdk";
import {
  BADGE_COLORS,
  type BadgeColor,
  colorOf,
  DIRECTIONS,
  type Direction,
  DOT_CLASS,
  GROUPINGS,
  type Grouping,
  type MvgConfig,
  TRANSPORT_TYPES,
  type TransportType,
} from "./config";

type Station = ApiSchemas["Station"];

/** Search starts after this many characters and a short pause in typing. */
const MIN_SEARCH_CHARS = 2;
const SEARCH_DEBOUNCE_MS = 300;

/**
 * Form of the MVG configuration (concept module-mvg): stop search through the config helper,
 * transport types and the numeric settings. Every change replaces the whole object.
 */
export function ConfigForm({
  value,
  onChange,
  errors,
  helpers,
  disabled,
}: ConfigFormProps<MvgConfig>) {
  const t = useModuleTranslations();
  const messageFor = useModuleErrorMessage();
  const errorAt = (path: string) => {
    const found = errors.find((error) => error.path === path);
    return found
      ? messageFor(new ApiError({ status: 422, code: found.code, detail: null, meta: null }))
      : undefined;
  };

  const search = (q: string) => helpers.get<Station[]>(`/stations?q=${encodeURIComponent(q)}`);
  const available = useAvailableTypes(value.station, search);
  const offered = available ? TRANSPORT_TYPES.filter((type) => available.includes(type)) : [];

  return (
    <div className="flex flex-col gap-6">
      <StationSearch
        station={value.station}
        error={errorAt("station.global_id")}
        disabled={disabled}
        search={search}
        onChoose={(station, types) =>
          onChange({
            ...value,
            station,
            // Only what the stop serves can be selected: start with all of it.
            transport_types: TRANSPORT_TYPES.filter((type) => types.includes(type)),
          })
        }
      />

      <fieldset className="flex flex-col gap-2 border-t border-border pt-4" disabled={disabled}>
        <legend className="text-md font-semibold text-text">{t("form.transportTypes")}</legend>
        <p className="text-sm text-text-muted">{t("form.transportTypesHelp")}</p>
        {errorAt("transport_types") ? (
          <p role="alert" className="text-sm font-semibold text-danger">
            {errorAt("transport_types")}
          </p>
        ) : null}
        {!value.station.global_id ? (
          <p className="text-sm text-text-muted">{t("form.chooseStationFirst")}</p>
        ) : available === null ? (
          <p className="text-sm text-text-muted">{t("form.searching")}</p>
        ) : offered.length === 0 ? (
          <p className="text-sm text-text-muted">{t("form.noTransportTypes")}</p>
        ) : (
          offered.map((type) => (
            <div key={type} className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2">
              <FormField label={t(`transport.${type}`)} layout="inline">
                <Checkbox
                  checked={value.transport_types.includes(type)}
                  onCheckedChange={() =>
                    onChange({
                      ...value,
                      transport_types: toggle(TRANSPORT_TYPES, value.transport_types, type),
                    })
                  }
                />
              </FormField>
              {value.transport_types.includes(type) ? (
                <ColorPicker
                  label={t("form.colorOf", { type: t(`transport.${type}`) })}
                  value={colorOf(value, type)}
                  names={(color) => t(`color.${color}`)}
                  disabled={disabled}
                  onChange={(color) =>
                    onChange({ ...value, colors: { ...value.colors, [type]: color } })
                  }
                />
              ) : null}
            </div>
          ))
        )}
      </fieldset>

      <div className="border-t border-border pt-4">
        <FormField label={t("form.grouping")} help={t("form.groupingHelp")} layout="group">
          <RadioGroup
            value={value.grouping ?? "none"}
            disabled={disabled}
            onValueChange={(grouping) => onChange({ ...value, grouping: grouping as Grouping })}
            options={GROUPINGS.map((grouping) => ({
              value: grouping,
              label: t(`form.groupings.${grouping}`),
              description: t(`form.groupings.${grouping}Help`),
            }))}
          />
        </FormField>
      </div>

      {value.grouping === "type_direction" && value.transport_types.length > 0 ? (
        <fieldset className="flex flex-col gap-3 border-t border-border pt-4" disabled={disabled}>
          <legend className="text-md font-semibold text-text">{t("form.directionNames")}</legend>
          <p className="text-sm text-text-muted">{t("form.directionNamesHelp")}</p>
          <div className="grid gap-4 sm:grid-cols-2">
            {value.transport_types.flatMap((type) =>
              DIRECTIONS.map((direction) => (
                <FormField
                  key={`${type}-${direction}`}
                  label={t("form.directionNameOf", {
                    direction: t(`form.directions.${direction}`),
                    type: t(`transport.${type}`),
                  })}
                  error={errorAt(`direction_names.${type}.${direction}`)}
                  disabled={disabled}
                >
                  <Input
                    value={value.direction_names?.[type]?.[direction] ?? ""}
                    placeholder={t("form.directionNamePlaceholder")}
                    onChange={(event) =>
                      onChange(withDirectionName(value, type, direction, event.target.value))
                    }
                  />
                </FormField>
              )),
            )}
          </div>
        </fieldset>
      ) : null}

      <div className="grid gap-4 border-t border-border pt-4 sm:grid-cols-2">
        <NumberField
          label={t("form.delayThreshold")}
          value={value.delay_threshold_minutes ?? 2}
          min={0}
          max={30}
          error={errorAt("delay_threshold_minutes")}
          disabled={disabled}
          onChange={(delay_threshold_minutes) => onChange({ ...value, delay_threshold_minutes })}
        />
        <NumberField
          label={t("form.refreshSeconds")}
          value={value.refresh_seconds ?? 60}
          min={60}
          max={300}
          error={errorAt("refresh_seconds")}
          disabled={disabled}
          onChange={(refresh_seconds) => onChange({ ...value, refresh_seconds })}
        />
      </div>
    </div>
  );
}

/** Sets one direction name; an empty one is removed, so the config never holds blank names. */
function withDirectionName(
  config: MvgConfig,
  type: TransportType,
  direction: Direction,
  name: string,
): MvgConfig {
  const names = { ...config.direction_names?.[type], [direction]: name };
  if (name.trim() === "") delete names[direction];
  const next = { ...config.direction_names, [type]: names };
  if (Object.keys(names).length === 0) delete next[type];
  const { direction_names: _old, ...rest } = config;
  return (Object.keys(next).length > 0 ? { ...rest, direction_names: next } : rest) as MvgConfig;
}

/** Adds or removes `item`, keeping the order of `all`. */
function toggle<T extends TransportType>(all: readonly T[], current: readonly T[], item: T): T[] {
  const next = current.includes(item)
    ? current.filter((entry) => entry !== item)
    : [...current, item];
  return all.filter((entry) => next.includes(entry));
}

/**
 * Transport types served by the chosen stop, from the stop search (the config only stores id and
 * name). `null` while unknown; a stop that no longer turns up offers nothing.
 */
function useAvailableTypes(
  station: MvgConfig["station"],
  search: (query: string) => Promise<Station[]>,
): readonly string[] | null {
  const [found, setFound] = useState<{ id: string; types: readonly string[] } | null>(null);
  const searchRef = useRef(search);
  searchRef.current = search;
  useEffect(() => {
    if (!station.global_id || found?.id === station.global_id) return;
    let current = true;
    searchRef
      .current(station.name)
      .then((stations) => {
        if (!current) return;
        const entry = stations.find((s) => s.global_id === station.global_id);
        setFound({ id: station.global_id, types: entry?.transport_types ?? [] });
      })
      .catch(() => {
        if (current) setFound({ id: station.global_id, types: [] });
      });
    return () => {
      current = false;
    };
  }, [station.global_id, station.name, found?.id]);
  return found?.id === station.global_id ? found.types : null;
}

/** Swatches of the palette for one transport type; the chosen one has a solid ring. */
function ColorPicker({
  label,
  value,
  names,
  disabled,
  onChange,
}: {
  label: string;
  value: BadgeColor;
  names: (color: BadgeColor) => string;
  disabled?: boolean;
  onChange: (color: BadgeColor) => void;
}) {
  return (
    <fieldset aria-label={label} className="flex flex-wrap gap-2">
      {BADGE_COLORS.map((color) => (
        <button
          key={color}
          type="button"
          aria-pressed={color === value}
          aria-label={names(color)}
          title={names(color)}
          disabled={disabled}
          onClick={() => onChange(color)}
          className={`flex size-8 items-center justify-center rounded-full border-2 text-surface ${DOT_CLASS[color]} ${color === value ? "border-text" : "border-transparent"}`}
        >
          {color === value ? <Icon icon={Check} small /> : null}
        </button>
      ))}
    </fieldset>
  );
}

function NumberField({
  label,
  value,
  min,
  max,
  error,
  disabled,
  onChange,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  error?: string;
  disabled?: boolean;
  onChange: (value: number) => void;
}) {
  return (
    <FormField label={label} error={error} disabled={disabled}>
      <Input
        type="number"
        inputMode="numeric"
        min={min}
        max={max}
        value={value}
        onChange={(event) => onChange(Number(event.target.value))}
      />
    </FormField>
  );
}

function StationSearch({
  station,
  error,
  disabled,
  search,
  onChoose,
}: {
  station: MvgConfig["station"];
  error?: string;
  disabled?: boolean;
  search: (query: string) => Promise<Station[]>;
  onChoose: (station: MvgConfig["station"], types: readonly string[]) => void;
}) {
  const t = useModuleTranslations();
  const messageFor = useModuleErrorMessage();
  const [term, setTerm] = useState("");
  const [results, setResults] = useState<Station[] | null>(null);
  const [searching, setSearching] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);
  const [changing, setChanging] = useState(false);
  const showSearch = !station.global_id || changing;

  // Search while typing: wait for a pause, then ask once. Answers to older queries are dropped.
  const latest = useRef(0);
  const searchRef = useRef(search);
  const messageRef = useRef(messageFor);
  searchRef.current = search;
  messageRef.current = messageFor;
  useEffect(() => {
    const query = term.trim();
    if (query.length < MIN_SEARCH_CHARS) {
      latest.current += 1;
      setResults(null);
      setSearching(false);
      setFailure(null);
      return;
    }
    const id = latest.current + 1;
    latest.current = id;
    const timer = setTimeout(async () => {
      setSearching(true);
      setFailure(null);
      try {
        const found = await searchRef.current(query);
        if (latest.current === id) setResults(found);
      } catch (caught) {
        if (latest.current === id) {
          setResults(null);
          setFailure(messageRef.current(caught));
        }
      } finally {
        if (latest.current === id) setSearching(false);
      }
    }, SEARCH_DEBOUNCE_MS);
    return () => clearTimeout(timer);
  }, [term]);

  return (
    <div className="flex flex-col gap-3">
      <p className="text-md font-semibold text-text">{t("form.station")}</p>
      <p className="text-sm text-text-muted">{t("form.stationHelp")}</p>
      <p className="text-md text-text" aria-live="polite">
        {station.global_id
          ? t("form.chosen", { name: station.name, id: station.global_id })
          : t("form.noneChosen")}
      </p>
      {error ? (
        <p role="alert" className="text-sm font-semibold text-danger">
          {error}
        </p>
      ) : null}
      {showSearch ? (
        <>
          <FormField label={t("form.stationSearch")} disabled={disabled}>
            <Input
              value={term}
              onChange={(event) => setTerm(event.target.value)}
              autoComplete="off"
              spellCheck={false}
            />
          </FormField>
          {searching ? <p className="text-sm text-text-muted">{t("form.searching")}</p> : null}
          {failure ? (
            <p role="alert" className="text-sm font-semibold text-danger">
              {failure}
            </p>
          ) : null}
          {results ? (
            results.length === 0 ? (
              <p className="text-sm text-text-muted">{t("form.noStations")}</p>
            ) : (
              <List aria-label={t("form.station")}>
                {results.map((entry) => (
                  <ListRow
                    key={entry.global_id}
                    selected={entry.global_id === station.global_id}
                    secondary={entry.global_id}
                    onSelect={
                      disabled
                        ? undefined
                        : () => {
                            onChoose(
                              { global_id: entry.global_id, name: entry.name },
                              entry.transport_types,
                            );
                            setTerm("");
                            setChanging(false);
                          }
                    }
                  >
                    {entry.name}
                  </ListRow>
                ))}
              </List>
            )
          ) : null}
        </>
      ) : (
        <div>
          <Button variant="secondary" disabled={disabled} onClick={() => setChanging(true)}>
            {t("form.change")}
          </Button>
        </div>
      )}
    </div>
  );
}
