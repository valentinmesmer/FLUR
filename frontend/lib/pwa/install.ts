// SPDX-License-Identifier: MIT
/**
 * How FLUR can be installed on this device (concept frontend-architecture › PWA). Pure: the
 * caller passes what the browser reports.
 *
 * - `installed`: running as the installed app (standalone) – nothing to show.
 * - `prompt`: the browser offered installation (`beforeinstallprompt`: Chrome, Edge, Samsung
 *   Internet on Android and desktop) – one button installs.
 * - `ios`: iPhone or iPad (iPadOS reports a Mac with touch) – no install API, the hint explains
 *   "Teilen → Zum Home-Bildschirm".
 * - `none`: anything else (e.g. Firefox) – no hint.
 */
export type InstallWay = "installed" | "prompt" | "ios" | "none";

export interface InstallEnv {
  userAgent: string;
  maxTouchPoints: number;
  /** `display-mode: standalone` matches, or iOS reports `navigator.standalone`. */
  standalone: boolean;
  /** A deferred `beforeinstallprompt` event is waiting. */
  promptReady: boolean;
}

export function isAppleMobile({
  userAgent,
  maxTouchPoints,
}: Pick<InstallEnv, "userAgent" | "maxTouchPoints">) {
  return (
    /\b(iPhone|iPad|iPod)\b/.test(userAgent) ||
    (/\bMacintosh\b/.test(userAgent) && maxTouchPoints > 1)
  );
}

export function installWay(env: InstallEnv): InstallWay {
  if (env.standalone) return "installed";
  if (env.promptReady) return "prompt";
  if (isAppleMobile(env)) return "ios";
  return "none";
}
