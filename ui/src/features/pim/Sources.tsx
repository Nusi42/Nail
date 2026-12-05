/**
 * Where calendars, contacts and tasks come from (the calendars themselves:
 * `CalendarList.tsx`):
 *
 * - the `pim-sources` dialog: the sources (this computer, ICS / webcal
 *   subscriptions, CalDAV and CardDAV servers) with their state; sync now,
 *   remove, and add a subscription or server (tested first). A DAV source
 *   can use a mail account's login (`account=` in `accounts.kdl`).
 *
 * R6 (ADR 0239): a tool window — no footer Close (× is enough); Remove
 * asks first (`./Confirm.tsx`).
 */
import { useEffect, useId, useState, type SubmitEvent } from "react";
import { errorMessageId } from "../../api/client";
import type {
  Account,
  LocalizedMessage,
  PimSource,
  PimSourceConfig,
  PimSourceTestResult,
} from "../../api/generated";
import { useDateFormat } from "../../i18n/format";
import { useT } from "../../i18n/I18nProvider";
import { useAccounts } from "../../state/queries";
import { accountName } from "../shell/accountMenu";
import { Problem, problemOf, useChangeContext } from "./common";
import { formatInstant } from "./fmt";
import { usePim, usePimStore } from "./store";
import { pimWrite, usePimSources } from "./queries";
import { localZone } from "./time";
import { TextField } from "../../widgets/forms";
import { askPim } from "./Confirm";
import { REMOVE_SOURCE_DIALOG } from "./names";

export const SOURCE_KINDS = ["ics", "caldav", "carddav"] as const;
export type NewSourceKind = (typeof SOURCE_KINDS)[number];

/** A source id from a name (`Work calendars` → `work-calendars`), unique among `taken`. */
export function sourceIdFor(name: string, taken: readonly string[]): string {
  const base =
    name
      .toLowerCase()
      .normalize("NFKD")
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-+|-+$/g, "")
      .slice(0, 40) || "source";
  let id = base === "local" ? "local-1" : base;
  for (let n = 2; taken.includes(id); n++) id = `${base}-${String(n)}`;
  return id;
}

/**
 * The name a source shows: this computer's, its own, else its mail
 * account's (`account`; an Exchange account's source, ADR 0281), else its id.
 */
export function sourceName(
  t: (id: string) => string,
  source: PimSource | undefined,
  id: string,
  account?: Account,
): string {
  if (source?.kind === "local") return t("pim-source-local");
  if (source?.name) return source.name;
  if (account) return accountName(account, t("account-all"));
  return source?.id ?? id;
}

// ---------------------------------------------------------------------------
// Sources dialog

/** The `pim-sources` dialog. */
export function SourcesDialog() {
  return <SourcesPanel />;
}

/**
 * The sources with their state and the form to add one: the dialog's body,
 * and part of the settings page's calendar section.
 */
export function SourcesPanel() {
  const t = useT();
  const format = useDateFormat();
  const ctx = useChangeContext();
  const sources = usePimSources();
  const [problem, setProblem] = useState<LocalizedMessage | null>(null);
  const tz = localZone();

  const run = async (request: Parameters<typeof pimWrite>[1]) => {
    setProblem(null);
    try {
      await pimWrite(ctx, request, "Done");
    } catch (error) {
      setProblem(problemOf(error));
    }
  };

  return (
    <div data-part="pim.sources">
      <ul data-part="pim.sources.list" aria-label={t("pim-sources-label")}>
        {(sources.data ?? []).map((source) => (
          <li
            key={source.id}
            data-part="pim.sources.item"
            data-source={source.id}
            data-state={source.state}
          >
            <span data-part="pim.sources.name">{sourceName(t, source, source.id)}</span>
            <span data-part="pim.sources.kind">{t(`pim-source-kind-${source.kind}`)}</span>
            <span data-part="pim.sources.state">{t(`pim-source-state-${source.state}`)}</span>
            {source.last_sync_at && (
              <span data-part="pim.sources.synced">
                {t("pim-source-synced", {
                  time: formatInstant(format, source.last_sync_at, tz, {
                    dateStyle: "short",
                    timeStyle: "short",
                  }),
                })}
              </span>
            )}
            {source.localized && (
              <span data-part="pim.sources.error">
                {t(source.localized.id, source.localized.args)}
              </span>
            )}
            {source.kind !== "local" && (
              <>
                <button
                  type="button"
                  data-part="form.button"
                  aria-label={t("pim-source-sync-label", {
                    name: sourceName(t, source, source.id),
                  })}
                  onClick={() => void run({ type: "SyncPimSources", source_id: source.id })}
                >
                  {t("common-sync-now")}
                </button>
                <button
                  type="button"
                  data-part="form.button"
                  data-variant="danger"
                  aria-label={t("common-remove-named", {
                    name: sourceName(t, source, source.id),
                  })}
                  onClick={() => {
                    setProblem(null);
                    askPim(ctx.store, REMOVE_SOURCE_DIALOG, {
                      question: t("pim-remove-source-question", {
                        name: sourceName(t, source, source.id),
                      }),
                      detail: t("pim-remove-source-note"),
                      action: t("pim-remove-source"),
                      run: async () => {
                        await pimWrite(
                          ctx,
                          { type: "RemovePimSource", source_id: source.id },
                          "Done",
                        );
                      },
                    });
                  }}
                >
                  {t("pim-remove-source-ask")}
                </button>
              </>
            )}
          </li>
        ))}
      </ul>
      <Problem message={problem} />
      <AddSourceForm taken={(sources.data ?? []).map((s) => s.id)} />
      <div data-part="pim.editor.actions">
        <button
          type="button"
          data-part="form.button"
          onClick={() => void run({ type: "SyncPimSources", source_id: null })}
        >
          {t("pim-sources-sync-all")}
        </button>
      </div>
    </div>
  );
}

function AddSourceForm({ taken }: { taken: readonly string[] }) {
  const t = useT();
  const ctx = useChangeContext();
  const accounts = useAccounts();
  const ids = {
    kind: useId(),
    url: useId(),
    account: useId(),
    user: useId(),
    password: useId(),
    color: useId(),
    refresh: useId(),
  };
  // A `webcal:` link Nail was opened with fills in the subscription (taken
  // when the dialog opens).
  const pim = usePimStore();
  const takeLaunchUrl = usePim((s) => s.setSubscribeUrl);
  const [launchUrl] = useState(() => pim.getState().subscribeUrl);
  useEffect(() => {
    if (launchUrl !== null) takeLaunchUrl(null);
  }, [launchUrl, takeLaunchUrl]);
  const [kind, setKind] = useState<NewSourceKind>("ics");
  const [name, setName] = useState("");
  const [url, setUrl] = useState(launchUrl ?? "");
  const [account, setAccount] = useState("");
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [color, setColor] = useState("");
  const [refresh, setRefresh] = useState("");
  const [tested, setTested] = useState<PimSourceTestResult | null>(null);
  const [problem, setProblem] = useState<LocalizedMessage | null>(null);
  const [added, setAdded] = useState(false);
  const [busy, setBusy] = useState(false);
  const realAccounts = (accounts.data ?? []).filter((a) => a.kind !== "virtual");

  const config = (): PimSourceConfig => {
    const refreshMinutes =
      refresh.trim() === "" ? null : Math.max(1, Math.trunc(Number(refresh)) || 1);
    const auth =
      kind !== "ics" && !account && username.trim()
        ? { method: "password" as const, username: username.trim(), secret: null, mechanism: null }
        : null;
    return {
      id: sourceIdFor(name || url || kind, taken),
      name: name.trim() || null,
      enabled: true,
      settings:
        kind === "ics"
          ? {
              kind: "ics",
              url: url.trim(),
              color: color.trim() || null,
              alarms: false,
              refresh_minutes: refreshMinutes,
              auth: null,
            }
          : {
              kind,
              account: account || null,
              url: url.trim() || null,
              auth,
              refresh_minutes: refreshMinutes,
            },
    };
  };
  const secret = () =>
    kind !== "ics" && !account && password ? { kind: "password" as const, password } : null;

  const test = async () => {
    setBusy(true);
    setProblem(null);
    setTested(null);
    try {
      const answer = await ctx.client.request(
        { type: "TestPimSource", config: config(), secret: secret() },
        "PimSourceTested",
      );
      setTested(answer.result);
    } catch (error) {
      setProblem(problemOf(error));
    } finally {
      setBusy(false);
    }
  };

  const add = async (event: SubmitEvent) => {
    event.preventDefault();
    setBusy(true);
    setProblem(null);
    setAdded(false);
    try {
      await pimWrite(
        ctx,
        { type: "AddPimSource", config: config(), secret: secret() },
        "PimSourceSaved",
      );
      setAdded(true);
      setName("");
      setUrl("");
      setPassword("");
      setTested(null);
    } catch (error) {
      setProblem(problemOf(error));
    } finally {
      setBusy(false);
    }
  };

  return (
    <form data-part="pim.sources.add" onSubmit={(e) => void add(e)} aria-busy={busy}>
      <h3 data-part="form.section.title">{t("pim-source-add")}</h3>
      <div data-part="form.field" data-field="kind">
        <label data-part="form.label" htmlFor={ids.kind}>
          {t("common-kind")}
        </label>
        <select
          id={ids.kind}
          data-part="form.select"
          value={kind}
          onChange={(e) => {
            setKind(e.target.value as NewSourceKind);
          }}
        >
          {SOURCE_KINDS.map((k) => (
            <option key={k} value={k}>
              {t(`pim-source-kind-${k}`)}
            </option>
          ))}
        </select>
      </div>
      <TextField labelId="common-name" name="name" value={name} onChange={setName} />
      {kind !== "ics" && (
        <div data-part="form.field" data-field="account">
          <label data-part="form.label" htmlFor={ids.account}>
            {t("pim-source-account")}
          </label>
          <select
            id={ids.account}
            data-part="form.select"
            value={account}
            onChange={(e) => {
              setAccount(e.target.value);
            }}
          >
            <option value="">{t("pim-source-account-none")}</option>
            {realAccounts.map((a) => (
              <option key={a.id} value={a.id}>
                {a.name || a.email}
              </option>
            ))}
          </select>
        </div>
      )}
      <div data-part="form.field" data-field="url">
        <label data-part="form.label" htmlFor={ids.url}>
          {kind === "ics" ? t("pim-source-feed-url") : t("pim-source-server-url")}
        </label>
        <input
          id={ids.url}
          data-part="form.input"
          type="url"
          value={url}
          onChange={(e) => {
            setUrl(e.target.value);
          }}
        />
      </div>
      {kind !== "ics" && !account && (
        <>
          <div data-part="form.field" data-field="username">
            <label data-part="form.label" htmlFor={ids.user}>
              {t("pim-source-username")}
            </label>
            <input
              id={ids.user}
              data-part="form.input"
              autoComplete="username"
              value={username}
              onChange={(e) => {
                setUsername(e.target.value);
              }}
            />
          </div>
          <div data-part="form.field" data-field="password">
            <label data-part="form.label" htmlFor={ids.password}>
              {t("common-password")}
            </label>
            <input
              id={ids.password}
              data-part="form.input"
              type="password"
              autoComplete="current-password"
              value={password}
              onChange={(e) => {
                setPassword(e.target.value);
              }}
            />
          </div>
        </>
      )}
      {kind === "ics" && (
        <div data-part="form.field" data-field="color">
          <label data-part="form.label" htmlFor={ids.color}>
            {t("pim-calendar-color")}
          </label>
          <input
            id={ids.color}
            data-part="form.input"
            value={color}
            onChange={(e) => {
              setColor(e.target.value);
            }}
          />
        </div>
      )}
      <div data-part="form.field" data-field="refresh">
        <label data-part="form.label" htmlFor={ids.refresh}>
          {t("pim-source-refresh")}
        </label>
        <input
          id={ids.refresh}
          data-part="form.input"
          data-width="short"
          type="number"
          inputMode="numeric"
          min={1}
          value={refresh}
          onChange={(e) => {
            setRefresh(e.target.value);
          }}
        />
      </div>
      {tested && (
        <div data-part="pim.sources.test" data-state={tested.ok ? "ok" : "error"} role="status">
          {tested.ok ? (
            <>
              <p data-part="pim.sources.test.text">
                {t("pim-source-test-ok", { count: tested.collections.length })}
              </p>
              <ul data-part="pim.sources.test.collections">
                {tested.collections.map((c) => (
                  <li key={c.url} data-part="pim.sources.test.collection">
                    {c.name}
                  </li>
                ))}
              </ul>
            </>
          ) : (
            <p data-part="pim.sources.test.text">
              {tested.localized
                ? t(tested.localized.id, tested.localized.args)
                : t(errorMessageId(tested.error ?? "internal"))}
            </p>
          )}
        </div>
      )}
      {added && (
        <p data-part="pim.sources.added" role="status">
          {t("pim-source-added")}
        </p>
      )}
      <Problem message={problem} />
      <div data-part="pim.editor.actions">
        <button type="button" data-part="form.button" disabled={busy} onClick={() => void test()}>
          {t("common-test")}
        </button>
        <button
          type="submit"
          data-part="form.button"
          data-variant="primary"
          disabled={busy || (kind === "ics" && !url.trim())}
        >
          {t("common-add")}
        </button>
      </div>
    </form>
  );
}
