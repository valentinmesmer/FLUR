// SPDX-License-Identifier: MIT
import { ChevronLeft, ChevronRight } from "lucide-react";
import type { ReactNode } from "react";
import { Button } from "./button";
import { cn } from "./cn";
import { Icon } from "./icon";
import { IconButton } from "./icon-button";

export interface StepperProps {
  /** What is shown right now (month, round). Announced when it changes. */
  title: string;
  /** Muted second line. */
  description?: ReactNode;
  previousLabel: string;
  nextLabel: string;
  onPrevious: () => void;
  onNext: () => void;
  previousDisabled?: boolean;
  nextDisabled?: boolean;
  /** Back to the default position; pass it only while the view is somewhere else. */
  reset?: { label: string; onClick: () => void };
  className?: string;
}

/** The one way to page through periods: arrows left and right of the title. Fits any width. */
export function Stepper({
  title,
  description,
  previousLabel,
  nextLabel,
  onPrevious,
  onNext,
  previousDisabled,
  nextDisabled,
  reset,
  className,
}: StepperProps) {
  return (
    <div className={cn("flex flex-col items-center gap-1", className)}>
      <div className="flex w-full items-center gap-2">
        <IconButton
          variant="secondary"
          label={previousLabel}
          disabled={previousDisabled}
          onClick={onPrevious}
        >
          <Icon icon={ChevronLeft} />
        </IconButton>
        <div className="flex min-w-0 flex-1 flex-col text-center" aria-live="polite">
          <p className="text-md font-semibold text-text">{title}</p>
          {description ? <p className="text-sm text-text-muted">{description}</p> : null}
        </div>
        <IconButton variant="secondary" label={nextLabel} disabled={nextDisabled} onClick={onNext}>
          <Icon icon={ChevronRight} />
        </IconButton>
      </div>
      {reset ? (
        <Button variant="ghost" onClick={reset.onClick}>
          {reset.label}
        </Button>
      ) : null}
    </div>
  );
}
