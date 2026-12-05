/**
 * Small labelled form controls and the server editor shared by the account
 * setup wizard and the account settings. Labels are Fluent ids; styling is
 * the theme's (`form.*` parts).
 */
import { useId, type ReactNode } from "react";
import {
  DEFAULT_PORTS,
  type AuthConfig,
  type IncomingServer,
  type MailProtocol,
  type OutgoingServer,
  type ServerEndpoint,
  type TlsMode,
} from "../api/generated";
import { useT } from "../i18n/I18nProvider";
import type { MessageArgs } from "../i18n/localizer";

/**
 * A control that is small on purpose (ADR 0160): the skin sizes it
 * (`theme/skin.ts` `CONTROL_WIDTHS`) instead of filling its field's column.
 */
export type ControlWidth = "short" | "medium" | "content";

interface FieldProps {
  /** The control's id when something else refers to it (else a fresh one). */
  id?: string;
  /** Fluent id of the label. */
  labelId: string;
  /** Arguments of the label message. */
  args?: MessageArgs;
  /** Fluent id of a hint shown under the control. */
  hintId?: string;
  name: string;
}

/**
 * The frame of a labelled control: `form.field` with the label for the
 * control `id`, the control (`children`) and an optional hint
 * (`${id}-hint`, for the control's `aria-describedby`).
 */
export function LabelledField({
  name,
  id,
  label,
  hint,
  children,
}: {
  name: string;
  id: string;
  /** The label text (already translated). */
  label: string;
  /** The hint text (already translated). */
  hint?: string | null;
  children: ReactNode;
}) {
  return (
    <div data-part="form.field" data-field={name}>
      <label data-part="form.label" htmlFor={id}>
        {label}
      </label>
      {children}
      {hint && (
        <span data-part="form.hint" id={`${id}-hint`}>
          {hint}
        </span>
      )}
    </div>
  );
}

/** A labelled field around the control `render(id)` builds; the hint is `hintId`'s text. */
function Field({
  id: givenId,
  labelId,
  args,
  hintId,
  name,
  render,
}: FieldProps & { render: (id: string, hinted: string | undefined) => ReactNode }) {
  const t = useT();
  const freshId = useId();
  const id = givenId ?? freshId;
  return (
    <LabelledField name={name} id={id} label={t(labelId, args)} hint={hintId ? t(hintId) : null}>
      {render(id, hintId ? `${id}-hint` : undefined)}
    </LabelledField>
  );
}

export function TextField({
  id: givenId,
  labelId,
  args,
  hintId,
  hint,
  name,
  value,
  onChange,
  type = "text",
  required = false,
  autoComplete = "off",
  inputMode,
  focusOnMount = false,
  disabled = false,
  readOnly = false,
  invalid = false,
  maxLength,
  spellCheck,
}: FieldProps & {
  /** Hint text already translated (wins over `hintId`). */
  hint?: string;
  value: string;
  onChange: (value: string) => void;
  type?: "text" | "email" | "password" | "url";
  required?: boolean;
  autoComplete?: string;
  inputMode?: "text" | "numeric";
  focusOnMount?: boolean;
  disabled?: boolean;
  readOnly?: boolean;
  invalid?: boolean;
  maxLength?: number;
  spellCheck?: boolean;
}) {
  const t = useT();
  const freshId = useId();
  const id = givenId ?? freshId;
  const hintText = hint ?? (hintId ? t(hintId) : null);
  return (
    <LabelledField name={name} id={id} label={t(labelId, args)} hint={hintText}>
      <input
        id={id}
        data-part="form.input"
        type={type}
        name={name}
        value={value}
        required={required}
        autoComplete={autoComplete}
        inputMode={inputMode}
        // eslint-disable-next-line jsx-a11y/no-autofocus -- a login step moves the focus to its first field (the step replaced the previous one).
        autoFocus={focusOnMount}
        disabled={disabled}
        readOnly={readOnly}
        maxLength={maxLength}
        spellCheck={spellCheck}
        aria-invalid={invalid || undefined}
        aria-describedby={hintText ? `${id}-hint` : undefined}
        onChange={(event) => {
          onChange(event.target.value);
        }}
      />
    </LabelledField>
  );
}

export function TextAreaField({
  value,
  onChange,
  ...field
}: FieldProps & { value: string; onChange: (value: string) => void }) {
  return (
    <Field
      {...field}
      render={(id) => (
        <textarea
          id={id}
          data-part="form.textarea"
          name={field.name}
          value={value}
          onChange={(event) => {
            onChange(event.target.value);
          }}
        />
      )}
    />
  );
}

export function NumberField({
  value,
  onChange,
  min = 0,
  max,
  ...field
}: FieldProps & {
  value: number | null;
  onChange: (value: number | null) => void;
  min?: number;
  max?: number;
}) {
  return (
    <Field
      {...field}
      render={(id, hinted) => (
        <input
          id={id}
          data-part="form.input"
          data-width="short"
          type="number"
          name={field.name}
          min={min}
          max={max}
          value={value ?? ""}
          aria-describedby={hinted}
          onChange={(event) => {
            const n = event.target.value === "" ? null : Number(event.target.value);
            onChange(n === null || Number.isNaN(n) ? null : n);
          }}
        />
      )}
    />
  );
}

export interface Choice {
  value: string;
  /** Fluent id, or literal text when `literal` is set (e.g. an address). */
  label: string;
  literal?: boolean;
}

export function SelectField({
  value,
  choices,
  onChange,
  width,
  ...field
}: FieldProps & {
  value: string;
  choices: readonly Choice[];
  onChange: (value: string) => void;
  /** Leave out to fill the field's column. */
  width?: ControlWidth;
}) {
  const t = useT();
  return (
    <Field
      {...field}
      render={(id) => (
        <select
          id={id}
          data-part="form.select"
          data-width={width}
          name={field.name}
          value={value}
          onChange={(event) => {
            onChange(event.target.value);
          }}
        >
          {choices.map((c) => (
            <option key={c.value} value={c.value}>
              {c.literal ? c.label : t(c.label)}
            </option>
          ))}
        </select>
      )}
    />
  );
}

export function CheckField({
  labelId,
  args,
  name,
  checked,
  onChange,
}: FieldProps & { checked: boolean; onChange: (checked: boolean) => void }) {
  const t = useT();
  return (
    <label data-part="form.check" data-field={name}>
      <input
        data-part="form.checkbox"
        type="checkbox"
        name={name}
        checked={checked}
        onChange={(event) => {
          onChange(event.target.checked);
        }}
      />
      <span data-part="form.check.label">{t(labelId, args)}</span>
    </label>
  );
}

/** A titled group of fields. */
export function Section({ titleId, children }: { titleId: string; children: ReactNode }) {
  const t = useT();
  return (
    <fieldset data-part="form.section">
      <legend data-part="form.section.title">{t(titleId)}</legend>
      {children}
    </fieldset>
  );
}

// ---------------------------------------------------------------------------
// Servers

/** Default port of a protocol for a TLS mode (`nail_api::default_port`, generated). */
export function defaultPort(protocol: MailProtocol, tls: TlsMode): number {
  return DEFAULT_PORTS[protocol][tls];
}

const TLS_CHOICES: Choice[] = [
  { value: "implicit", label: "server-tls-implicit" },
  { value: "starttls", label: "server-tls-starttls" },
  { value: "plaintext", label: "server-tls-plaintext" },
];

/** Changes the TLS mode, moving the port along when it was the old default. */
export function withTls(
  protocol: MailProtocol,
  server: ServerEndpoint,
  tls: TlsMode,
): ServerEndpoint {
  const port =
    server.port === defaultPort(protocol, server.tls) ? defaultPort(protocol, tls) : server.port;
  return { ...server, tls, port };
}

/** An incoming server with some of its protocol's options changed. */
export function withOptions<S extends IncomingServer>(server: S, patch: Partial<S["options"]>): S {
  return { ...server, options: { ...server.options, ...patch } };
}

/** Login name of an auth config (empty for `none`). */
export function usernameOf(auth: AuthConfig): string {
  if (auth.method === "password" || auth.method === "oauth2") return auth.username;
  if (auth.method === "client-certificate" || auth.method === "windows") {
    return auth.username ?? "";
  }
  return "";
}

function withUsername(auth: AuthConfig, username: string): AuthConfig {
  if (auth.method === "password" || auth.method === "oauth2") return { ...auth, username };
  if (auth.method === "client-certificate" || auth.method === "windows") {
    return { ...auth, username: username || null };
  }
  return auth;
}

/** How the user signs in: a password, or an OAuth provider id. */
export type SignIn = { kind: "password" } | { kind: "oauth2"; provider: string } | { kind: "none" };

export function signInOf(auth: AuthConfig): SignIn {
  if (auth.method === "oauth2") return { kind: "oauth2", provider: auth.provider };
  if (auth.method === "none") return { kind: "none" };
  return { kind: "password" };
}

/** Applies a sign-in method to an auth config, keeping the login name. */
export function withSignIn(auth: AuthConfig, signIn: SignIn): AuthConfig {
  const username = usernameOf(auth);
  switch (signIn.kind) {
    case "password":
      return { method: "password", username, secret: null, mechanism: null };
    case "oauth2":
      return {
        method: "oauth2",
        username,
        provider: signIn.provider,
        secret: null,
        mechanism: null,
      };
    case "none":
      return { method: "none" };
  }
}

/** Switches an incoming server between IMAP and POP3 with fresh options. */
export function withProtocol(server: IncomingServer, protocol: "imap" | "pop3"): IncomingServer {
  if (server.protocol === protocol) return server;
  const endpoint = { ...server.server, port: defaultPort(protocol, server.server.tls) };
  return protocol === "imap"
    ? {
        protocol,
        server: endpoint,
        options: { poll_interval_secs: null, compress: null, max_connections: null },
      }
    : {
        protocol,
        server: endpoint,
        options: {
          poll_interval_secs: null,
          leave_on_server: null,
          delete_after_days: null,
          delete_when_deleted_locally: null,
        },
      };
}

/** Host, port, security and login name of one server. */
export function EndpointFields({
  name,
  protocol,
  server,
  onChange,
}: {
  name: string;
  protocol: MailProtocol;
  server: ServerEndpoint;
  onChange: (server: ServerEndpoint) => void;
}) {
  return (
    <>
      <TextField
        labelId="server-host"
        name={`${name}-host`}
        value={server.host}
        required
        onChange={(host) => {
          onChange({ ...server, host: host.trim() });
        }}
      />
      <NumberField
        labelId="server-port"
        name={`${name}-port`}
        value={server.port}
        min={1}
        max={65535}
        onChange={(port) => {
          onChange({ ...server, port: port ?? defaultPort(protocol, server.tls) });
        }}
      />
      <SelectField
        labelId="server-tls"
        name={`${name}-tls`}
        value={server.tls}
        choices={TLS_CHOICES}
        onChange={(tls) => {
          onChange(withTls(protocol, server, tls as TlsMode));
        }}
      />
      {server.auth.method !== "none" && (
        <TextField
          labelId="server-username"
          name={`${name}-username`}
          value={usernameOf(server.auth)}
          onChange={(username) => {
            onChange({ ...server, auth: withUsername(server.auth, username) });
          }}
        />
      )}
    </>
  );
}

/** IMAP and POP3 accounts switch between each other. */
const MAIL_PROTOCOL_CHOICES: readonly Choice[] = [
  { value: "imap", label: "server-protocol-imap" },
  { value: "pop3", label: "server-protocol-pop3" },
];

/** A Gmail API account stays one: no IMAP / POP3 conversion from here. */
const GMAIL_PROTOCOL_CHOICES: readonly Choice[] = [
  { value: "gmail", label: "server-protocol-gmail" },
];

/**
 * A new IMAP / POP3 account's protocols (ADR 0281): IMAP, POP3 or the
 * Gmail API, whatever discovery proposed; an account that exists keeps its
 * kind.
 */
const SETUP_PROTOCOL_CHOICES: readonly Choice[] = [
  ...MAIL_PROTOCOL_CHOICES,
  ...GMAIL_PROTOCOL_CHOICES,
];

/** The mail protocol of an incoming server (an Exchange account's engine, M3c). */
export function mailProtocolOf(incoming: IncomingServer): MailProtocol {
  if (incoming.protocol === "exchange") {
    return incoming.options.engine === "ews" ? "ews" : "graph";
  }
  return incoming.protocol;
}

/** An Exchange account stays one too (M3c; its engine is an account option). */
const EXCHANGE_PROTOCOL_CHOICES: readonly Choice[] = [
  { value: "exchange", label: "server-protocol-exchange" },
];

/**
 * The protocol choices for an incoming server; `offerGmail` for a new
 * account (the account setup), which may still become any of IMAP, POP3
 * and the Gmail API (R14, ADR 0281).
 */
export function protocolChoices(incoming: IncomingServer, offerGmail = false): readonly Choice[] {
  if (incoming.protocol === "exchange") return EXCHANGE_PROTOCOL_CHOICES;
  if (offerGmail) return SETUP_PROTOCOL_CHOICES;
  if (incoming.protocol === "gmail") return GMAIL_PROTOCOL_CHOICES;
  return MAIL_PROTOCOL_CHOICES;
}

/** A protocol the server editor can switch to. */
export type EditorProtocol = "imap" | "pop3" | "gmail";

function isEditorProtocol(value: string): value is EditorProtocol {
  return value === "imap" || value === "pop3" || value === "gmail";
}

/**
 * Editor for the incoming server (protocol + endpoint). Without
 * `onProtocol` it switches between IMAP and POP3 itself; the account setup
 * passes `onProtocol` and `offerGmail` (a new account may become a
 * Gmail API one, ADR 0281), since a switch to or from the Gmail API also changes the
 * outgoing server.
 */
export function IncomingFields({
  incoming,
  onChange,
  onProtocol,
  offerGmail = false,
}: {
  incoming: IncomingServer;
  onChange: (incoming: IncomingServer) => void;
  onProtocol?: (protocol: EditorProtocol) => void;
  offerGmail?: boolean;
}) {
  return (
    <Section titleId="server-incoming">
      <SelectField
        labelId="server-protocol"
        name="incoming-protocol"
        value={incoming.protocol}
        choices={protocolChoices(incoming, offerGmail)}
        onChange={(protocol) => {
          if (!isEditorProtocol(protocol)) return;
          if (onProtocol) onProtocol(protocol);
          else if (protocol !== "gmail") onChange(withProtocol(incoming, protocol));
        }}
      />
      <EndpointFields
        name="incoming"
        protocol={mailProtocolOf(incoming)}
        server={incoming.server}
        onChange={(server) => {
          onChange({ ...incoming, server });
        }}
      />
    </Section>
  );
}

/** Editor for the outgoing (SMTP) server. */
export function OutgoingFields({
  outgoing,
  onChange,
}: {
  outgoing: OutgoingServer;
  onChange: (outgoing: OutgoingServer) => void;
}) {
  return (
    <Section titleId="server-outgoing">
      <EndpointFields
        name="outgoing"
        protocol="smtp"
        server={outgoing.server}
        onChange={(server) => {
          onChange({ ...outgoing, server });
        }}
      />
    </Section>
  );
}

/** The sign-in choices: password, the built-in OAuth providers and configured ones. */
export function signInChoices(providers: readonly string[]): Choice[] {
  const ids = [...new Set(["google", "microsoft", ...providers])];
  return [
    { value: "password", label: "sign-in-password" },
    ...ids.map((id) =>
      id === "google" || id === "microsoft"
        ? { value: `oauth2:${id}`, label: `sign-in-oauth-${id}` }
        : // A provider configured in accounts.kdl is shown by its id.
          { value: `oauth2:${id}`, label: id, literal: true },
    ),
  ];
}

export function signInValue(signIn: SignIn): string {
  return signIn.kind === "oauth2" ? `oauth2:${signIn.provider}` : signIn.kind;
}

export function parseSignIn(value: string): SignIn {
  if (value.startsWith("oauth2:")) return { kind: "oauth2", provider: value.slice(7) };
  return value === "none" ? { kind: "none" } : { kind: "password" };
}
