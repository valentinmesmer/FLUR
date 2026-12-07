// SPDX-License-Identifier: MIT
"use client";

import { useEffect, useRef, useState } from "react";
import { Button, FormField, Input, List, ListRow } from "@/components/ui";
import {
  ApiError,
  type ApiSchemas,
  type ConfigFormProps,
  useModuleErrorMessage,
  useModuleTranslations,
} from "@/module-sdk";
import type { WeatherConfig } from "./config";

type Place = ApiSchemas["Place"];

/** Search starts after this many characters and a short pause in typing. */
const MIN_SEARCH_CHARS = 2;
const SEARCH_DEBOUNCE_MS = 300;

/**
 * Form of the weather configuration (concept module-weather, rule WE7): the place is found by
 * name through the config helper, nobody types coordinates. Every change replaces the whole
 * object.
 */
export function ConfigForm({
  value,
  onChange,
  errors,
  helpers,
  disabled,
}: ConfigFormProps<WeatherConfig>) {
  const t = useModuleTranslations();
  const messageFor = useModuleErrorMessage();
  const errorAt = (...paths: string[]) => {
    const found = errors.find((error) => paths.includes(error.path));
    return found
      ? messageFor(new ApiError({ status: 422, code: found.code, detail: null, meta: null }))
      : undefined;
  };

  return (
    <div className="flex flex-col gap-6">
      <PlaceSearch
        location={value.location}
        error={errorAt("location.name", "location.latitude", "location.longitude")}
        disabled={disabled}
        search={(q) => helpers.get<Place[]>(`/places?q=${encodeURIComponent(q)}`)}
        onChoose={(place) =>
          onChange({
            ...value,
            location: {
              name: place.name,
              latitude: place.latitude,
              longitude: place.longitude,
            },
          })
        }
      />

      <div className="border-t border-border pt-4">
        <FormField
          label={t("config.refresh_seconds.label")}
          help={t("config.refresh_seconds.help")}
          error={errorAt("refresh_seconds")}
          disabled={disabled}
        >
          <Input
            type="number"
            inputMode="numeric"
            min={300}
            max={1800}
            value={value.refresh_seconds ?? 600}
            onChange={(event) =>
              onChange({ ...value, refresh_seconds: Number(event.target.value) })
            }
          />
        </FormField>
      </div>
    </div>
  );
}

function PlaceSearch({
  location,
  error,
  disabled,
  search,
  onChoose,
}: {
  location: WeatherConfig["location"];
  error?: string;
  disabled?: boolean;
  search: (query: string) => Promise<Place[]>;
  onChoose: (place: Place) => void;
}) {
  const t = useModuleTranslations();
  const messageFor = useModuleErrorMessage();
  const [term, setTerm] = useState("");
  const [results, setResults] = useState<Place[] | null>(null);
  const [searching, setSearching] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);
  const [changing, setChanging] = useState(false);
  const showSearch = !location.name || changing;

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
      <p className="text-md font-semibold text-text">{t("config.location.label")}</p>
      <p className="text-sm text-text-muted">{t("config.location.help")}</p>
      <p className="text-md text-text" aria-live="polite">
        {location.name
          ? t("config.location.chosen", { name: location.name })
          : t("config.location.noneChosen")}
      </p>
      {error ? (
        <p role="alert" className="text-sm font-semibold text-danger">
          {error}
        </p>
      ) : null}
      {showSearch ? (
        <>
          <FormField label={t("config.location.search")} disabled={disabled}>
            <Input
              value={term}
              placeholder={t("config.location.searchPlaceholder")}
              onChange={(event) => setTerm(event.target.value)}
              autoComplete="off"
              spellCheck={false}
            />
          </FormField>
          {searching ? (
            <p className="text-sm text-text-muted">{t("config.location.searching")}</p>
          ) : null}
          {failure ? (
            <p role="alert" className="text-sm font-semibold text-danger">
              {failure}
            </p>
          ) : null}
          {results ? (
            results.length === 0 ? (
              <p className="text-sm text-text-muted">{t("config.location.none")}</p>
            ) : (
              <List aria-label={t("config.location.label")}>
                {results.map((entry) => (
                  <ListRow
                    key={`${entry.latitude}:${entry.longitude}:${entry.name}`}
                    selected={
                      entry.latitude === location.latitude &&
                      entry.longitude === location.longitude &&
                      entry.name === location.name
                    }
                    secondary={entry.region || undefined}
                    onSelect={
                      disabled
                        ? undefined
                        : () => {
                            onChoose(entry);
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
            {t("config.location.change")}
          </Button>
        </div>
      )}
    </div>
  );
}
