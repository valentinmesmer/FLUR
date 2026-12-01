// SPDX-License-Identifier: MIT
"use client";

import { Share, X } from "lucide-react";
import { useTranslations } from "next-intl";
import { useEffect, useId, useState } from "react";
import { Button, Icon, IconButton, Monogram } from "@/components/ui";
import { type InstallWay, installWay } from "@/lib/pwa/install";
import { promptInstall, useInstallPromptReady } from "@/lib/pwa/install-prompt";

/** Per-device convenience: the hint stays hidden once dismissed (concept frontend-architecture › PWA). */
export const INSTALL_HINT_KEY = "flur-install-hint";

function readDismissed(): boolean {
  try {
    return window.localStorage.getItem(INSTALL_HINT_KEY) === "dismissed";
  } catch {
    return false;
  }
}

function writeDismissed() {
  try {
    window.localStorage.setItem(INSTALL_HINT_KEY, "dismissed");
  } catch {
    // Storage blocked (private mode): the hint just comes back next time.
  }
}

function isStandalone(): boolean {
  const ios = (window.navigator as Navigator & { standalone?: boolean }).standalone === true;
  return ios || window.matchMedia?.("(display-mode: standalone)").matches === true;
}

/**
 * "FLUR als App": one quiet card above the home screen. With a browser install offer one button
 * installs; on iPhone and iPad one sentence explains Share → Add to Home Screen. Hidden when
 * running installed, after dismissing it, and where installing is not possible.
 */
export function InstallHint() {
  const t = useTranslations("shell.install");
  const titleId = useId();
  const promptReady = useInstallPromptReady();
  // Decided after mounting: the server knows neither the device nor the storage.
  const [env, setEnv] = useState<{ standalone: boolean; dismissed: boolean } | null>(null);
  useEffect(() => {
    setEnv({ standalone: isStandalone(), dismissed: readDismissed() });
  }, []);

  if (!env || env.dismissed) return null;
  const way: InstallWay = installWay({
    userAgent: window.navigator.userAgent,
    maxTouchPoints: window.navigator.maxTouchPoints ?? 0,
    standalone: env.standalone,
    promptReady,
  });
  if (way === "installed" || way === "none") return null;

  const dismiss = () => {
    writeDismissed();
    setEnv({ ...env, dismissed: true });
  };

  return (
    <section
      aria-labelledby={titleId}
      className="flex items-start gap-3 rounded-md border border-border bg-surface p-4"
    >
      <Monogram className="size-10" />
      <div className="flex min-w-0 flex-1 flex-col gap-1">
        <h2 id={titleId} className="text-md font-semibold text-text">
          {t("title")}
        </h2>
        {way === "prompt" ? (
          <>
            <p className="text-sm text-text-muted">{t("prompt")}</p>
            <div className="pt-2">
              <Button variant="primary" onClick={() => void promptInstall()}>
                {t("install")}
              </Button>
            </div>
          </>
        ) : (
          <p className="text-sm text-text-muted">
            {t.rich("ios", {
              share: () => <Icon icon={Share} small className="inline align-text-bottom" />,
              strong: (chunks) => <strong className="font-semibold text-text">{chunks}</strong>,
            })}
          </p>
        )}
      </div>
      <IconButton label={t("dismiss")} onClick={dismiss} className="-mt-2 -mr-2">
        <Icon icon={X} />
      </IconButton>
    </section>
  );
}
