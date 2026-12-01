// SPDX-License-Identifier: MIT
"use client";

import { Plus, X } from "lucide-react";
import { useState } from "react";
import { Icon, IconButton, Input } from "@/components/ui";
import { useModuleTranslations } from "@/module-sdk";

/**
 * Specification tags of an item (rule BR3). Tags are joined with ", " at Bring!, so a tag may not
 * contain a comma; the field reports that before the request is sent.
 */
export function TagEditor({
  tags,
  onChange,
  disabled,
}: {
  tags: string[];
  onChange: (tags: string[]) => void;
  disabled?: boolean;
}) {
  const t = useModuleTranslations();
  const [draft, setDraft] = useState("");
  const [problem, setProblem] = useState<string | null>(null);

  function add() {
    const tag = draft.trim();
    if (tag === "") return;
    if (tag.includes(",")) {
      setProblem(t("tags.comma"));
      return;
    }
    setProblem(null);
    setDraft("");
    if (!tags.includes(tag)) onChange([...tags, tag]);
  }

  return (
    <fieldset className="flex flex-col gap-2" disabled={disabled}>
      <legend className="text-md font-semibold text-text">{t("tags.label")}</legend>
      <p className="text-sm text-text-muted">{t("tags.help")}</p>
      <div className="flex items-center gap-2">
        <Input
          aria-label={t("tags.input")}
          placeholder={t("tags.placeholder")}
          className="min-w-0 flex-1"
          value={draft}
          aria-invalid={problem ? true : undefined}
          onChange={(event) => setDraft(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter") {
              event.preventDefault();
              add();
            }
          }}
        />
        <IconButton label={t("tags.add")} onClick={add}>
          <Icon icon={Plus} />
        </IconButton>
      </div>
      {problem ? (
        <p role="alert" className="text-sm font-semibold text-danger">
          {problem}
        </p>
      ) : null}
      {tags.length > 0 ? (
        <ul className="flex flex-wrap gap-2 pt-1">
          {tags.map((tag) => (
            <li
              key={tag}
              className="flex items-center gap-1 rounded-sm border border-border-strong py-1 pr-1 pl-3 text-md text-text"
            >
              {tag}
              <IconButton
                label={t("tags.remove", { tag })}
                onClick={() => onChange(tags.filter((entry) => entry !== tag))}
              >
                <Icon icon={X} small />
              </IconButton>
            </li>
          ))}
        </ul>
      ) : null}
    </fieldset>
  );
}
