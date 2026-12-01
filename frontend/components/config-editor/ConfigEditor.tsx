// SPDX-License-Identifier: MIT
"use client";

import { Download, Upload } from "lucide-react";
import { useTranslations } from "next-intl";
import { type ChangeEvent, useCallback, useRef } from "react";
import { Button, Icon, useToast } from "@/components/ui";
import { ApiError } from "@/lib/api/errors";
import {
  type ConfigFieldError,
  type ConfigSchema,
  type ModuleConfig,
  ModuleHost,
  type RegisteredModule,
  useConfigHelpers,
  useModuleErrorMessage,
} from "@/module-sdk";
import { SchemaForm } from "./SchemaForm";
import { parseConfigYaml, stringifyConfig } from "./yaml";

export interface ConfigEditorProps {
  tenantId: string;
  /** The instance whose config is edited. */
  instanceId: string;
  timeZone?: string;
  /** The module (for its custom `ConfigForm` and catalog). */
  module: Pick<RegisteredModule, "type" | "ConfigForm">;
  schema: ConfigSchema;
  value: ModuleConfig;
  onChange: (next: ModuleConfig) => void;
  /** Problems of the last save or check; shown at the fields and as a list below the form. */
  errors?: readonly ConfigFieldError[];
  /** File name (without extension) for the YAML export. */
  fileName: string;
  disabled?: boolean;
}

/**
 * The configuration as a form, plus YAML import and export. Import parses the file and replaces
 * the configuration when it is valid YAML; export downloads the current configuration.
 * Server errors are shown at their fields and as a list.
 */
export function ConfigEditor(props: ConfigEditorProps) {
  return (
    <ModuleHost
      tenantId={props.tenantId}
      actorKind="user"
      timeZone={props.timeZone}
      moduleType={props.module.type}
    >
      <ConfigEditorBody {...props} />
    </ModuleHost>
  );
}

function ConfigEditorBody({
  instanceId,
  module,
  schema,
  value,
  onChange,
  errors = [],
  fileName,
  disabled,
}: ConfigEditorProps) {
  const t = useTranslations("modules.editor");
  const { toast } = useToast();
  const moduleMessage = useModuleErrorMessage();
  const helpers = useConfigHelpers();
  const fileInput = useRef<HTMLInputElement>(null);

  const messageFor = useCallback(
    (code: string) => moduleMessage(new ApiError({ status: 422, code, detail: null, meta: null })),
    [moduleMessage],
  );

  const yaml = stringifyConfig(value);

  function exportFile() {
    const url = URL.createObjectURL(new Blob([yaml], { type: "application/yaml" }));
    const link = document.createElement("a");
    link.href = url;
    link.download = `${fileName}.yaml`;
    link.click();
    URL.revokeObjectURL(url);
  }

  async function importFile(event: ChangeEvent<HTMLInputElement>) {
    const file = event.target.files?.[0];
    event.target.value = "";
    if (!file) return;
    const result = parseConfigYaml(await readText(file));
    if (result.ok) {
      onChange(result.value);
      toast({ title: t("imported") });
    } else {
      toast({
        title: t("importFailed"),
        description: t("parseError", { line: result.line, message: result.message }),
        tone: "danger",
      });
    }
  }

  const Custom = module.ConfigForm;

  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-col gap-2 sm:flex-row sm:flex-wrap">
        <Button variant="secondary" onClick={exportFile}>
          <Icon icon={Download} />
          {t("exportYaml")}
        </Button>
        <Button variant="secondary" disabled={disabled} onClick={() => fileInput.current?.click()}>
          <Icon icon={Upload} />
          {t("importYaml")}
        </Button>
        <input
          ref={fileInput}
          type="file"
          accept=".yaml,.yml,application/yaml,text/yaml"
          aria-label={t("importYaml")}
          className="hidden"
          onChange={importFile}
        />
      </div>
      {Custom ? (
        <Custom
          instanceId={instanceId}
          value={value}
          onChange={onChange}
          schema={schema}
          errors={errors}
          helpers={helpers}
          disabled={disabled}
        />
      ) : (
        <SchemaForm
          schema={schema}
          value={value}
          onChange={onChange}
          errors={errors}
          messageFor={messageFor}
          disabled={disabled}
        />
      )}
      {errors.length > 0 ? (
        <ul aria-label={t("errorsLabel")} className="flex flex-col gap-1">
          {errors.map((error) => (
            <li key={`${error.path}:${error.code}`} className="text-md text-danger">
              <span className="font-semibold">{error.path || t("rootPath")}</span>
              {": "}
              {messageFor(error.code)}
            </li>
          ))}
        </ul>
      ) : null}
    </div>
  );
}

function readText(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result ?? ""));
    reader.onerror = () => reject(reader.error);
    reader.readAsText(file);
  });
}
