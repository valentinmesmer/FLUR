// SPDX-License-Identifier: MIT
"use client";

import {
  createContext,
  type ReactNode,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
} from "react";

export type ThemeChoice = "light" | "dark" | "system";
export type ScaleChoice = "default" | "kiosk";

export const THEME_STORAGE_KEY = "flur-theme";

interface ThemeApi {
  /** The user's choice; `system` follows `prefers-color-scheme`. */
  theme: ThemeChoice;
  setTheme: (theme: ThemeChoice) => void;
  /** Applies a theme for this page view only; nothing is written to storage (kiosk displays). */
  setTransientTheme: (theme: ThemeChoice) => void;
  scale: ScaleChoice;
  setScale: (scale: ScaleChoice) => void;
}

const ThemeContext = createContext<ThemeApi | null>(null);

export function useTheme(): ThemeApi {
  const api = useContext(ThemeContext);
  if (!api) throw new Error("useTheme requires <ThemeProvider>.");
  return api;
}

function readStored(key: string): ThemeChoice | undefined {
  try {
    const value = window.localStorage.getItem(key);
    return value === "light" || value === "dark" || value === "system" ? value : undefined;
  } catch {
    return undefined;
  }
}

export interface ThemeProviderProps {
  defaultTheme?: ThemeChoice;
  /** `kiosk` sets `data-scale="kiosk"` (larger type, 56 px targets). */
  defaultScale?: ScaleChoice;
  /** localStorage key for the theme choice; `null` disables persistence (kiosk). */
  storageKey?: string | null;
  children: ReactNode;
}

/**
 * Sets `data-theme` (`light` | `dark`, absent for `system`) and `data-scale` on `<html>`, which
 * `styles/tokens.css` reacts to. Render `<ThemeScript />` in `<head>` to avoid a flash.
 */
export function ThemeProvider({
  defaultTheme = "system",
  defaultScale = "default",
  storageKey = THEME_STORAGE_KEY,
  children,
}: ThemeProviderProps) {
  const [theme, setThemeState] = useState<ThemeChoice>(defaultTheme);
  const [scale, setScale] = useState<ScaleChoice>(defaultScale);
  const [ready, setReady] = useState(false);

  useEffect(() => {
    if (storageKey) {
      const stored = readStored(storageKey);
      if (stored) setThemeState(stored);
    }
    setReady(true);
  }, [storageKey]);

  useEffect(() => {
    if (!ready) return;
    const root = document.documentElement;
    if (theme === "system") root.removeAttribute("data-theme");
    else root.setAttribute("data-theme", theme);
    if (scale === "kiosk") root.setAttribute("data-scale", "kiosk");
    else root.removeAttribute("data-scale");
  }, [ready, theme, scale]);

  const setTheme = useCallback(
    (next: ThemeChoice) => {
      setThemeState(next);
      if (!storageKey) return;
      try {
        window.localStorage.setItem(storageKey, next);
      } catch {
        // Storage can be blocked; the choice then lasts for this page view only.
      }
    },
    [storageKey],
  );

  const api = useMemo(
    () => ({ theme, setTheme, setTransientTheme: setThemeState, scale, setScale }),
    [theme, setTheme, scale],
  );
  return <ThemeContext.Provider value={api}>{children}</ThemeContext.Provider>;
}

/** Inline script for `<head>`: applies the stored theme before first paint. */
export function ThemeScript({ storageKey = THEME_STORAGE_KEY }: { storageKey?: string }) {
  const code = `try{var t=localStorage.getItem(${JSON.stringify(storageKey)});if(t==="light"||t==="dark")document.documentElement.setAttribute("data-theme",t)}catch(e){}`;
  // biome-ignore lint/security/noDangerouslySetInnerHtml: static script built from a constant key
  return <script dangerouslySetInnerHTML={{ __html: code }} />;
}
