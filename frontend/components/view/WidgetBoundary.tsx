// SPDX-License-Identifier: MIT
"use client";

import { useTranslations } from "next-intl";
import { Component, type ReactNode } from "react";
import { ErrorState } from "@/components/ui";

function WidgetFailure({ name, onRetry }: { name: string; onRetry: () => void }) {
  const t = useTranslations("dashboard");
  return <ErrorState message={t("widgetFailed", { name })} onRetry={onRetry} />;
}

interface State {
  failed: boolean;
}

/** One failing widget must not take the dashboard down: it shows its own error and a retry. */
export class WidgetBoundary extends Component<{ name: string; children: ReactNode }, State> {
  state: State = { failed: false };

  static getDerivedStateFromError(): State {
    return { failed: true };
  }

  componentDidCatch(error: unknown) {
    console.error("Widget failed", error);
  }

  render() {
    if (this.state.failed) {
      return (
        <WidgetFailure name={this.props.name} onRetry={() => this.setState({ failed: false })} />
      );
    }
    return this.props.children;
  }
}
