/**
 * A folder's Properties (R10, ADR 0264; `folder.properties`): a small
 * information window with the folder's name, path, account, role, the
 * message and unread counts and what it synchronizes (its sync policy,
 * `GetFolderSyncPolicy`). Nothing to edit here: "Synchronization…" in the
 * folder's menu changes the policy. The counts follow the folder list.
 */
import type { Folder } from "../../api/generated";
import { useLocale, useT } from "../../i18n/I18nProvider";
import type { DialogProps } from "../../layout/dialogRegistry";
import { useAccounts, useFolders } from "../../state/queries";
import { useAccountName } from "../../widgets/AccountSwitcher";
import { folderDisplayName } from "../../widgets/folderNames";
import { DialogFooter } from "../../widgets/dialog";
import { EmptyDialog, LoadingDialog } from "../../widgets/DialogStates";
import { bodiesText, useFolderSyncPolicy } from "../sync";
import { FOLDER_DIALOG_PART } from "./names";
import { useFolderProperties } from "./store";

/** One fact of the window: its label and value. */
interface Fact {
  key: string;
  labelId: string;
  value: string;
}

/** The name of a folder's role (`folder-role-*`; ordinary folders: `mail-menus-role-other`). */
export function roleMessageId(folder: Pick<Folder, "role">): string {
  return folder.role === "other" ? "mail-menus-role-other" : `folder-role-${folder.role}`;
}

export function FolderPropertiesDialog({ close }: DialogProps) {
  const t = useT();
  const locale = useLocale();
  const target = useFolderProperties();
  const folders = useFolders(target?.accountId ?? null);
  const accounts = useAccounts().data ?? [];
  const nameOf = useAccountName();
  const policy = useFolderSyncPolicy(target?.id ?? null);
  const folder = folders.data?.find((f) => f.id === target?.id);
  const part = FOLDER_DIALOG_PART;
  const count = new Intl.NumberFormat(locale);
  if (folder === undefined) {
    return folders.isPending && target !== null ? (
      <LoadingDialog part={part} textPart={`${FOLDER_DIALOG_PART}.intro`} />
    ) : (
      <EmptyDialog
        part={part}
        textPart={`${FOLDER_DIALOG_PART}.intro`}
        hintId="folders-gone"
        close={close}
      />
    );
  }
  const account = accounts.find((a) => a.id === folder.account_id);
  const sync = policy.data;
  const facts: Fact[] = [
    { key: "path", labelId: "mail-menus-properties-path", value: folder.path },
    {
      key: "account",
      labelId: "mail-menus-properties-account",
      value: account ? nameOf(account) : folder.account_id,
    },
    { key: "role", labelId: "mail-menus-properties-role", value: t(roleMessageId(folder)) },
    {
      key: "total",
      labelId: "mail-menus-properties-total",
      value: count.format(folder.total),
    },
    {
      key: "unread",
      labelId: "mail-menus-properties-unread",
      value: count.format(folder.unread),
    },
  ];
  if (sync !== undefined) {
    facts.push({
      key: "sync",
      labelId: "mail-menus-properties-sync",
      value: t("sync-current", {
        bodies: bodiesText(sync.bodies, t),
        synced: sync.enabled ? "yes" : "no",
        idle: sync.idle ? "yes" : "no",
      }),
    });
  }
  return (
    <div data-part={part} data-dialog="properties">
      <p data-part={`${FOLDER_DIALOG_PART}.intro`}>{folderDisplayName(folder, t)}</p>
      <dl data-part={`${FOLDER_DIALOG_PART}.facts`}>
        {facts.map((fact) => (
          <div key={fact.key} data-part={`${FOLDER_DIALOG_PART}.fact`} data-fact={fact.key}>
            <dt data-part={`${FOLDER_DIALOG_PART}.label`}>{t(fact.labelId)}</dt>
            <dd data-part={`${FOLDER_DIALOG_PART}.value`}>{fact.value}</dd>
          </div>
        ))}
      </dl>
      <DialogFooter done={{ onDone: close }} />
    </div>
  );
}
