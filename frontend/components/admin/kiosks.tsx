// SPDX-License-Identifier: MIT
"use client";

import { Ban, KeyRound } from "lucide-react";
import { useTranslations } from "next-intl";
import { type FormEvent, useId, useState } from "react";
import {
  Badge,
  Button,
  ConfirmDialog,
  DataTable,
  type DataTableColumn,
  Dialog,
  FormField,
  Icon,
  IconButton,
  Input,
  PageHeader,
  useToast,
} from "@/components/ui";
import { useErrorMessage } from "@/lib/api/use-error-message";
import { formatCode } from "@/lib/kiosk/pairing";
import { copyText } from "./copy-link";
import { QrCode } from "./qr-code";
import {
  type CreatedDevice,
  type DeviceView,
  type PairingCode,
  useCreateKioskDevice,
  useKioskDevices,
  useNewPairingCode,
  useRevokeKioskDevice,
} from "./queries";
import { tableState } from "./query-view";
import { useTenantFormat } from "./use-today";

const TONE = { created: "neutral", paired: "neutral", revoked: "danger" } as const;

/** Wall-mounted devices: create (code shown once), new code, revoke (`/t/[slug]/admin/kiosks`). */
export function KiosksView() {
  const t = useTranslations("admin.kiosks");
  const message = useErrorMessage();
  const format = useTenantFormat();
  const devices = useKioskDevices();
  const [creating, setCreating] = useState(false);
  const [code, setCode] = useState<{ title: string; pairing: PairingCode } | null>(null);
  const [revoking, setRevoking] = useState<DeviceView | null>(null);
  const toast = useToast();
  const newCode = useNewPairingCode();

  const columns: DataTableColumn<DeviceView>[] = [
    {
      id: "name",
      header: t("columns.name"),
      cell: (row) => <span className="font-semibold">{row.name}</span>,
    },
    {
      id: "status",
      header: t("columns.status"),
      cell: (row) => <Badge tone={TONE[row.status]}>{t(`status.${row.status}`)}</Badge>,
    },
    {
      id: "seen",
      header: t("columns.lastSeen"),
      cell: (row) => (row.last_seen_at ? format.dateTime(row.last_seen_at) : t("neverSeen")),
    },
    {
      id: "actions",
      actions: true,
      header: t("columns.actions"),
      align: "end",
      cell: (row) =>
        row.status === "revoked" ? null : (
          <div className="flex justify-end gap-1">
            {row.status === "created" ? (
              <IconButton
                label={t("newCode")}
                onClick={() =>
                  newCode.mutate(row.id, {
                    onSuccess: (pairing) => setCode({ title: row.name, pairing }),
                    onError: (error) => toast.toast({ title: message(error), tone: "danger" }),
                  })
                }
              >
                <Icon icon={KeyRound} />
              </IconButton>
            ) : null}
            <IconButton label={t("revoke")} onClick={() => setRevoking(row)}>
              <Icon icon={Ban} />
            </IconButton>
          </div>
        ),
    },
  ];

  return (
    <div className="flex flex-col gap-6">
      <PageHeader
        title={t("title")}
        description={t("description")}
        actions={
          <Button variant="primary" onClick={() => setCreating(true)}>
            {t("add")}
          </Button>
        }
      />
      <DataTable
        label={t("tableLabel")}
        columns={columns}
        getRowId={(row) => row.id}
        emptyMessage={t("empty")}
        {...tableState(devices, (data) => data, message)}
      />
      {creating ? (
        <CreateKioskDialog
          onClose={() => setCreating(false)}
          onCreated={(created) => {
            setCreating(false);
            setCode({ title: created.device.name, pairing: created });
          }}
        />
      ) : null}
      {code ? (
        <PairingCodeDialog
          title={code.title}
          pairing={code.pairing}
          onClose={() => setCode(null)}
        />
      ) : null}
      {revoking ? <RevokeKioskDialog device={revoking} onClose={() => setRevoking(null)} /> : null}
    </div>
  );
}

function CreateKioskDialog({
  onClose,
  onCreated,
}: {
  onClose: () => void;
  onCreated: (created: CreatedDevice) => void;
}) {
  const formId = useId();
  const t = useTranslations("admin.kiosks");
  const message = useErrorMessage();
  const create = useCreateKioskDevice();
  const [name, setName] = useState("");

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    create.mutate({ name: name.trim() }, { onSuccess: onCreated });
  }

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      title={t("addTitle")}
      description={t("addDescription")}
      footer={
        <>
          <Button variant="secondary" onClick={onClose}>
            {t("cancel")}
          </Button>
          <Button
            type="submit"
            form={formId}
            variant="primary"
            disabled={create.isPending || !name.trim()}
          >
            {t("create")}
          </Button>
        </>
      }
    >
      <form id={formId} onSubmit={submit} className="flex flex-col gap-4">
        <FormField label={t("nameLabel")} required help={t("nameHelp")}>
          <Input value={name} onChange={(e) => setName(e.target.value)} required maxLength={60} />
        </FormField>
        {create.isError ? (
          <p role="alert" className="text-sm font-semibold text-danger">
            {message(create.error)}
          </p>
        ) : null}
      </form>
    </Dialog>
  );
}

/** The pairing code is shown once; closing the dialog ends access to it. */
function PairingCodeDialog({
  title,
  pairing,
  onClose,
}: {
  title: string;
  pairing: PairingCode;
  onClose: () => void;
}) {
  const t = useTranslations("admin.kiosks");
  const format = useTenantFormat();
  const toast = useToast();
  const kioskUrl = new URL("/kiosk", window.location.origin).toString();
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      title={t("codeTitle", { name: title })}
      description={t("codeDescription")}
      footer={
        <>
          <Button
            variant="secondary"
            onClick={async () => {
              const copied = await copyText(pairing.pairing_code);
              toast.toast(
                copied ? { title: t("copied") } : { title: t("copyFailed"), tone: "danger" },
              );
            }}
          >
            {t("copy")}
          </Button>
          <Button variant="primary" onClick={onClose}>
            {t("done")}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-4">
        <ol className="flex list-decimal flex-col gap-4 pl-5 text-md text-text marker:font-semibold marker:text-text-muted">
          <li className="flex flex-col gap-1 pl-1">
            <span>{t("codeStepOpen")}</span>
            <span className="break-all font-mono text-md font-semibold">{kioskUrl}</span>
            <QrCode value={kioskUrl} label={t("codeQrLabel")} />
          </li>
          <li className="flex flex-col gap-1 pl-1">
            <span>{t("codeStepEnter")}</span>
            <span className="font-mono text-2xl font-semibold tracking-wide">
              {formatCode(pairing.pairing_code)}
            </span>
          </li>
          <li className="pl-1">{t("codeStepTap")}</li>
        </ol>
        <p className="text-sm text-text-muted">
          {t("codeExpires", { time: format.dateTime(pairing.pairing_expires_at) })}
        </p>
      </div>
    </Dialog>
  );
}

function RevokeKioskDialog({ device, onClose }: { device: DeviceView; onClose: () => void }) {
  const t = useTranslations("admin.kiosks");
  const toast = useToast();
  const message = useErrorMessage();
  const revoke = useRevokeKioskDevice();
  return (
    <ConfirmDialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      destructive
      title={t("revokeTitle")}
      description={t("revokeDescription")}
      objectName={device.name}
      confirmLabel={t("revokeConfirm")}
      onConfirm={async () => {
        try {
          await revoke.mutateAsync(device.id);
          toast.toast({ title: t("revoked") });
        } catch (error) {
          toast.toast({ title: message(error), tone: "danger" });
          throw error;
        }
      }}
    />
  );
}
