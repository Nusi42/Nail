/**
 * The export wizard (dialog `export-wizard`, action `export.open`): what
 * (folders of an account with or without subfolders, the selected
 * message, calendars, address books, or the contacts a contact's menu
 * chose — R10, `contact.export`), the format (only the ones that can
 * write it: `ExportFormat::accepts`), the target file or folder, then the
 * job with progress and its report. An existing target is refused unless
 * "Replace" is ticked (`conflict`).
 */
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import type { ExportFormat, ExportSource, MboxVariant } from "../../api/generated";
import { useT } from "../../i18n/I18nProvider";
import type { DialogProps } from "../../layout/dialogRegistry";
import { useAccounts, useClient, useFolders } from "../../state/queries";
import { useUi } from "../../state/uiStore";
import { Check, CheckGroup, RadioGroup, SelectField, StepHeader } from "./Fields";
import { JobView, Problem } from "./Job";
import {
  EXPORT_FORMATS,
  MBOX_VARIANTS,
  exportAccepts,
  exportExtension,
  exportFilters,
  exportFormatId,
  exportIsDirectory,
  exportSourceIds,
  isAbsolutePath,
  mboxVariantId,
  EXPORT_SOURCE_KINDS,
} from "./model";
import { PathField, useSavePath } from "./PathField";
import { rememberJob, useAddressBooks, useCalendars } from "./queries";
import { usePortabilityState } from "./store";
import { useBusyAction } from "../../state/busyAction";
import { DialogFooter } from "../../widgets/dialog";
import { AccountChoiceField, PickerListField } from "../../widgets/pickers";

type SourceKind = ExportSource["type"];
const SOURCE_KINDS: readonly SourceKind[] = EXPORT_SOURCE_KINDS;

/** The export wizard's content. */
export function ExportWizard({ close }: { close: () => void }) {
  const t = useT();
  const client = useClient();
  const queryClient = useQueryClient();
  const selectedMessage = useUi((s) => s.selectedMessageId);
  const activeAccount = useUi((s) => s.activeAccountId);
  const activeFolder = useUi((s) => s.activeFolderId);
  const accounts = useAccounts();
  const real = (accounts.data ?? []).filter((a) => a.kind !== "virtual");
  const chosenContacts = usePortabilityState((s) => s.exportContacts);
  const [kind, setKind] = useState<SourceKind>(chosenContacts.length > 0 ? "contacts" : "folders");
  const [accountId, setAccountId] = useState<string | null>(
    activeAccount && real.some((a) => a.id === activeAccount) ? activeAccount : null,
  );
  const account = accountId ?? real[0]?.id ?? null;
  const folders = useFolders(account);
  const [folderIds, setFolderIds] = useState<string[]>(() => (activeFolder ? [activeFolder] : []));
  const [subfolders, setSubfolders] = useState(true);
  const calendars = useCalendars();
  const books = useAddressBooks();
  const [calendarIds, setCalendarIds] = useState<string[]>([]);
  const [bookIds, setBookIds] = useState<string[]>([]);
  const [format, setFormat] = useState<ExportFormat>("mbox");
  const [variant, setVariant] = useState<MboxVariant>("mboxrd");
  // `confirmed`: the Save dialog confirmed replacing an existing file.
  const { path, overwrite: confirmed, onChange: setPath } = useSavePath();
  const [overwrite, setOverwrite] = useState(false);
  const [headersOnly, setHeadersOnly] = useState(false);
  const { busy, problem, run } = useBusyAction();
  const [jobId, setJobId] = useState<string | null>(null);

  const accountFolders = (folders.data ?? []).map((f) => f.id);
  const chosenFolders = folderIds.filter((id) => accountFolders.includes(id));
  const source: ExportSource =
    kind === "folders"
      ? { type: "folders", folder_ids: chosenFolders, include_subfolders: subfolders }
      : kind === "messages"
        ? { type: "messages", message_ids: selectedMessage ? [selectedMessage] : [] }
        : kind === "calendars"
          ? { type: "calendars", calendar_ids: calendarIds }
          : kind === "contacts"
            ? { type: "contacts", contact_ids: chosenContacts }
            : { type: "address-books", address_book_ids: bookIds };
  const count = exportSourceIds(source).length;
  const formats = EXPORT_FORMATS.filter((f) => exportAccepts(f, kind));
  const chosenFormat = formats.includes(format) ? format : (formats[0] ?? "mbox");
  // Several folders / collections, or a folder format: the target is a folder
  // (chosen contacts are always one file).
  const toFolder =
    exportIsDirectory(chosenFormat) ||
    (count > 1 && kind !== "contacts") ||
    (kind === "folders" && subfolders);
  const ext = exportExtension(chosenFormat);

  const start = async () => {
    await run(async () => {
      const answer = await client.request(
        {
          type: "StartExport",
          source,
          format: chosenFormat,
          path: path.trim(),
          options: {
            overwrite: overwrite || (confirmed && !toFolder),
            mbox_variant: variant,
            allow_headers_only: headersOnly,
          },
        },
        "PortabilityJob",
      );
      rememberJob(queryClient, answer.job);
      setJobId(answer.job.job_id);
    });
  };

  if (jobId) {
    return (
      <div data-part="wizard" data-wizard="export" data-step="job">
        <div data-part="wizard.step-body" data-step="job">
          <StepHeader step={2} steps={2} titleId="portability-export-job-title" />
          <JobView jobId={jobId} />
          <DialogFooter done={{ onDone: close }} />
        </div>
      </div>
    );
  }

  return (
    <div data-part="wizard" data-wizard="export" data-step="options">
      <div data-part="wizard.step-body" data-step="options">
        <StepHeader step={1} steps={2} titleId="portability-export-title" />
        <RadioGroup<SourceKind>
          legend={t("portability-export-what")}
          field="source-kind"
          value={kind}
          onChange={setKind}
          choices={SOURCE_KINDS.map((k) => ({
            value: k,
            label: t(`portability-export-source-${k}`),
            disabled:
              (k === "messages" && selectedMessage === null) ||
              (k === "contacts" && chosenContacts.length === 0),
          }))}
        />
        {kind === "folders" && (
          <>
            <AccountChoiceField
              labelId="common-account"
              name="account"
              value={account}
              onChange={setAccountId}
            />
            <PickerListField
              kind="folder"
              folderValue="id"
              accountId={account}
              labelId="common-folders"
              name="folders"
              values={chosenFolders}
              onChange={setFolderIds}
            />
            <Check
              label={t("portability-export-subfolders")}
              field="subfolders"
              checked={subfolders}
              onChange={setSubfolders}
            />
          </>
        )}
        {kind === "messages" && (
          <p data-part="form.hint" data-field="messages">
            {t("portability-export-selected-message")}
          </p>
        )}
        {kind === "contacts" && (
          <p data-part="form.hint" data-field="contacts">
            {t("portability-export-chosen-contacts", { count: chosenContacts.length })}
          </p>
        )}
        {kind === "calendars" && (
          <CheckGroup
            legend={t("common-calendars")}
            field="calendars"
            selected={calendarIds}
            onChange={setCalendarIds}
            choices={(calendars.data ?? []).map((c) => ({ value: c.id, label: c.settings.name }))}
          />
        )}
        {kind === "address-books" && (
          <CheckGroup
            legend={t("portability-export-address-books")}
            field="address-books"
            selected={bookIds}
            onChange={setBookIds}
            choices={(books.data ?? []).map((b) => ({ value: b.id, label: b.settings.name }))}
          />
        )}
        <RadioGroup<ExportFormat>
          legend={t("common-format")}
          field="format"
          value={chosenFormat}
          onChange={setFormat}
          choices={formats.map((f) => ({ value: f, label: t(exportFormatId(f)) }))}
        />
        {chosenFormat === "mbox" && (
          <SelectField
            label={t("portability-export-mbox-variant")}
            field="mbox-variant"
            value={variant}
            onChange={(v) => {
              setVariant(v as MboxVariant);
            }}
          >
            {MBOX_VARIANTS.map((v) => (
              <option key={v} value={v}>
                {t(mboxVariantId(v))}
              </option>
            ))}
          </SelectField>
        )}
        <PathField
          labelId={toFolder ? "portability-export-target-folder" : "portability-export-target-file"}
          field="target-path"
          value={path}
          onChange={setPath}
          kind={toFolder ? "open-folder" : "save-file"}
          titleId="portability-export-pick-title"
          filters={toFolder ? [] : exportFilters(chosenFormat)}
          defaultPath={
            toFolder || ext === null ? null : `${t("portability-export-default-name")}.${ext}`
          }
        />
        <Check
          label={t("portability-export-overwrite")}
          field="overwrite"
          checked={overwrite}
          onChange={setOverwrite}
          hint={t("portability-export-overwrite-hint")}
        />
        {(kind === "folders" || kind === "messages") && (
          <Check
            label={t("portability-export-headers-only")}
            field="headers-only"
            checked={headersOnly}
            onChange={setHeadersOnly}
            hint={t("portability-export-headers-only-hint")}
          />
        )}
        {problem && <Problem problem={problem} />}
        <DialogFooter
          primary={{
            label: t("portability-export-start"),
            action: "start",
            disabled: count === 0 || !isAbsolutePath(path),
            onClick: () => void start(),
          }}
          cancel={{ onClick: close }}
          busy={busy}
        />
      </div>
    </div>
  );
}

export function ExportWizardDialog({ close }: DialogProps) {
  return <ExportWizard close={close} />;
}
