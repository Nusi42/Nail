import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent, { type UserEvent } from "@testing-library/user-event";
import type { DiscoveredAccount, IncomingServer } from "../api/generated";
import { GMAIL_API_HOST } from "../api/generated/constants";
import { gmailIncoming } from "../features/gmail/model";
import { securityDemoBySender } from "../features/security/mock";
import { createEnv, onPlatform, renderNode, widget, type Env } from "../test/harness";
import { accountProblems, newIdentity, parseAuthservIds } from "./AccountSettings";
import {
  accountSignIn,
  configFrom,
  manualCandidate,
  markedProposal,
  preferredCandidate,
  secretsFor,
  withAccountSignIn,
  withSetupProtocol,
} from "./AccountSetup";
import { defaultPort, protocolChoices, withProtocol, withTls } from "./forms";
import { pruneToMembers, virtualProblems, newVirtualAccount } from "./VirtualAccountEditor";
import { must } from "../test/must";
import {
  confirmSettingsQuestion,
  renderSettings,
  saveBar,
  saveSettingsDone,
  settingsQuestion,
} from "../features/settings/testing";
import { withCloseGuard } from "../test/closeGuard";
import { WindowLayer } from "../layout/WindowLayer";
import { renderWithProviders } from "../test/harness";

/** The roles of a dialog footer's buttons, in any order (the order is the footer's own test). */
function expectFooterRoles(footer: HTMLElement, roles: readonly string[]): void {
  const shown = [...footer.querySelectorAll("button")].map((b) => b.getAttribute("data-role"));
  expect(shown.sort()).toEqual([...roles].sort());
}

/** The Gmail API as discovery proposes it for a Google-hosted address (test data). */
const GMAIL_PROPOSAL: IncomingServer = {
  protocol: "gmail",
  server: {
    host: GMAIL_API_HOST,
    port: 443,
    tls: "implicit",
    auth: {
      method: "oauth2",
      username: "ada@example.org",
      provider: "google",
      secret: null,
      mechanism: null,
    },
  },
  options: { poll_interval_secs: null, max_poll_interval_secs: null },
};

/** Forwards OAuth results to the UI state, as the app's event handler does. */
function forwardOAuth(env: Env) {
  return env.transport.onEvent((event) => {
    if (event.type === "OAuthFinished") {
      env.store.getState().setOAuthResult(event.flow_id, event.error);
    }
  });
}

/** The account settings once the first account's form showed. */
async function accountSettings() {
  const user = userEvent.setup();
  const env = createEnv();
  renderSettings(env, "account-settings");
  await screen.findByRole("textbox", { name: "Account name" });
  return { user, env };
}

/**
 * In the setup's server editor: switches to the Gmail API (its host and
 * port, no outgoing server, Google sign-in) and back to IMAP, which shows
 * `imapHost` again.
 */
async function expectGmailSwitch(user: UserEvent, imapHost: string): Promise<void> {
  const incoming = screen.getByRole("group", { name: "Incoming mail" });
  const protocol = within(incoming).getByRole("combobox", { name: "Protocol" });
  expect(
    within(protocol)
      .getAllByRole("option")
      .map((o) => o.textContent),
  ).toEqual(["IMAP", "POP3", "Gmail API"]);
  await user.selectOptions(protocol, "Gmail API");
  expect(protocol).toHaveValue("gmail");
  expect(within(incoming).getByRole("textbox", { name: "Server" })).toHaveValue(GMAIL_API_HOST);
  expect(within(incoming).getByRole("spinbutton", { name: "Port" })).toHaveValue(
    defaultPort("gmail", "implicit"),
  );
  // Gmail sends through the API: no outgoing server; Google signs in.
  expect(screen.queryByRole("group", { name: "Outgoing mail" })).toBeNull();
  expect(screen.getByRole("combobox", { name: "Sign-in method" })).toHaveValue("oauth2:google");
  await user.selectOptions(protocol, "IMAP");
  expect(within(incoming).getByRole("textbox", { name: "Server" })).toHaveValue(imapHost);
  expect(screen.getByRole("group", { name: "Outgoing mail" })).toBeVisible();
}

/** The account setup with a Gmail address entered and Continue pressed. */
async function setupGmail(user: UserEvent, env: Env): Promise<void> {
  renderNode(widget("account-setup"), env);
  await user.type(screen.getByRole("textbox", { name: "Email address" }), "ada@gmail.com");
  await user.click(screen.getByRole("button", { name: "Continue" }));
}

describe("account-setup", () => {
  it("adds a password account: discover, confirm, test, save", async () => {
    const user = userEvent.setup();
    const env = createEnv({ state: { windows: ["account-setup"] } });
    const { container } = renderNode(widget("account-setup"), env);
    const setup = screen.getByRole("region", { name: "Add an account" });
    expect(setup).toHaveAttribute("data-step", "address");

    await user.type(screen.getByRole("textbox", { name: "Your name" }), "Ada");
    await user.type(screen.getByRole("textbox", { name: "Email address" }), "ada@example.net");
    await user.click(screen.getByRole("button", { name: "Continue" }));

    await waitFor(() => expect(setup).toHaveAttribute("data-step", "servers"));
    expect(screen.getByRole("radio", { name: /Your provider's configuration/ })).toBeChecked();
    expect(
      screen.getByText("Incoming (IMAP) imap.example.net:993, outgoing smtp.example.net:465"),
    ).toBeInTheDocument();
    const testButton = screen.getByRole("button", { name: "Test connection" });
    expect(testButton).toBeDisabled();
    await user.type(screen.getByLabelText("Password"), "secret");
    await user.click(testButton);

    await waitFor(() => expect(setup).toHaveAttribute("data-step", "test"));
    expect(screen.getByText("Nail can connect to your servers.")).toBeInTheDocument();
    const results = container.querySelectorAll('[data-part="account-setup.result"]');
    expect([...results].map((r) => r.getAttribute("data-state"))).toEqual(["ok", "ok"]);
    const tested = env.transport.requests.find((r) => r.type === "TestAccount");
    expect(tested).toMatchObject({
      config: { email: "ada@example.net", name: "Ada" },
      secrets: [
        { endpoint: "incoming", value: { kind: "password", password: "secret" } },
        { endpoint: "outgoing", value: { kind: "password", password: "secret" } },
      ],
    });

    await user.click(screen.getByRole("button", { name: "Add account" }));
    expect(await screen.findByText(/“Ada” was added/)).toBeInTheDocument();
    // R6: the result step shows only Done.
    expect(screen.queryByRole("button", { name: "Cancel" })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Done" }));
    expect(env.store.getState().activeAccountId).toBe("example");
    expect(env.store.getState().windows).toEqual([]);
  });

  it("has Cancel on every step and asks once something was typed", async () => {
    const user = userEvent.setup();
    const env = createEnv({ state: { windows: ["account-setup"] } });
    withCloseGuard(env);
    renderWithProviders(<WindowLayer layout={env.transport.data.layout} />, env);
    const dialog = await screen.findByRole("dialog", { name: "Add account" });
    const footer = () => must(dialog.querySelector<HTMLElement>('[data-part="dialog.footer"]'));
    expectFooterRoles(footer(), ["primary", "cancel"]);
    // Nothing typed: Cancel closes at once.
    await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
    await waitFor(() => {
      expect(env.store.getState().windows).toEqual([]);
    });
    act(() => {
      env.store.getState().openWindow("account-setup");
    });
    const again = await screen.findByRole("dialog", { name: "Add account" });
    await user.type(
      within(again).getByRole("textbox", { name: "Email address" }),
      "ada@example.net",
    );
    await user.click(within(again).getByRole("button", { name: "Continue" }));
    await waitFor(() => {
      expect(again.querySelector('[data-part="account-setup"]')).toHaveAttribute(
        "data-step",
        "servers",
      );
    });
    expectFooterRoles(must(again.querySelector<HTMLElement>('[data-part="dialog.footer"]')), [
      "primary",
      "secondary",
      "cancel",
    ]);
    await user.click(within(again).getByRole("button", { name: "Cancel" }));
    // Half an account cannot be saved: the prompt offers to discard it.
    const prompt = await screen.findByRole("dialog", { name: "Unsaved changes" });
    await user.click(within(prompt).getByRole("button", { name: "Keep editing" }));
    await waitFor(() => {
      expect(env.store.getState().windows).toEqual(["account-setup"]);
    });
    await user.click(within(again).getByRole("button", { name: "Cancel" }));
    const second = await screen.findByRole("dialog", { name: "Unsaved changes" });
    await user.click(within(second).getByRole("button", { name: "Discard changes" }));
    await waitFor(() => {
      expect(env.store.getState().windows).toEqual([]);
    });
    expect(env.transport.requests.some((r) => r.type === "AddAccount")).toBe(false);
  });

  it("signs in with OAuth when the provider needs it", async () => {
    const user = userEvent.setup();
    const env = createEnv();
    // Keep the sign-in pending long enough to observe the transient state even
    // on a loaded machine; the mock's default 20 ms delay made this flaky.
    env.transport.data.behaviour.workMs = 1500;
    const off = forwardOAuth(env);
    await setupGmail(user, env);
    expect(await screen.findByText("Google Mail", {}, { timeout: 5000 })).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Sign-in method" })).toHaveValue("oauth2:google");
    expect(screen.queryByLabelText("Password")).toBeNull();
    await user.click(screen.getByRole("button", { name: "Sign in with Google" }));
    expect(await screen.findByText("Finish signing in in your browser…")).toBeInTheDocument();
    expect(await screen.findByText("Signed in.", {}, { timeout: 5000 })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Test connection" }));
    await screen.findByText("Nail can connect to your servers.", {}, { timeout: 5000 });
    const tested = env.transport.requests.find((r) => r.type === "TestAccount");
    expect(tested?.type === "TestAccount" && tested.secrets[0]?.value.kind).toBe("oauth2");
    off();
  });

  it("reports failed sign-ins, failed tests and lets the user fix settings", async () => {
    const user = userEvent.setup();
    const env = createEnv();
    env.transport.data.behaviour.oauthError = "cancelled";
    const off = forwardOAuth(env);
    await setupGmail(user, env);
    await user.click(await screen.findByRole("button", { name: "Sign in with Google" }));
    expect(
      await screen.findByText("Sign-in failed: The operation was cancelled."),
    ).toBeInTheDocument();
    // Switch to a password and a wrong one: the test fails, but saving stays possible.
    fireEvent.change(screen.getByRole("combobox", { name: "Sign-in method" }), {
      target: { value: "password" },
    });
    await user.type(screen.getByLabelText("Password"), "wrong");
    await user.click(screen.getByRole("button", { name: "Test connection" }));
    expect(await screen.findAllByText("The server rejected the login.")).toHaveLength(2);
    expect(screen.getByRole("button", { name: "Add anyway" })).toBeEnabled();
    await user.click(screen.getByRole("button", { name: "Back" }));
    expect(screen.getByLabelText("Password")).toHaveValue("wrong");
    off();
  });

  it("asks for settings by hand when discovery finds nothing", async () => {
    const user = userEvent.setup();
    const env = createEnv();
    renderNode(widget("account-setup"), env);
    await user.type(screen.getByRole("textbox", { name: "Email address" }), "not-an-address");
    await user.click(screen.getByRole("button", { name: "Continue" }));
    expect(screen.getByRole("alert")).toHaveTextContent("Enter a complete email address");
    await user.clear(screen.getByRole("textbox", { name: "Email address" }));
    await user.type(screen.getByRole("textbox", { name: "Email address" }), "ada@home.invalid");
    await user.click(screen.getByRole("button", { name: "Continue" }));
    expect(await screen.findByText(/No settings were found/)).toBeInTheDocument();
    const incoming = screen.getByRole("group", { name: "Incoming mail" });
    const host = within(incoming).getByRole("textbox", { name: "Server" });
    expect(host).toHaveValue("imap.home.invalid");
    // IMAP is the default (ADR 0180): selected, and the first choice offered.
    expect(within(incoming).getByRole("combobox", { name: "Protocol" })).toHaveValue("imap");
    // R15 (ADR 0281): the Gmail API is offered for every new account, with
    // its own settings when discovery proposed none; back to the guess.
    await expectGmailSwitch(user, "imap.home.invalid");
    await user.clear(host);
    await user.type(host, "unreachable.home.invalid");
    fireEvent.change(within(incoming).getByRole("combobox", { name: "Security" }), {
      target: { value: "starttls" },
    });
    expect(within(incoming).getByRole("spinbutton", { name: "Port" })).toHaveValue(143);
    fireEvent.change(within(incoming).getByRole("combobox", { name: "Protocol" }), {
      target: { value: "pop3" },
    });
    expect(within(incoming).getByRole("spinbutton", { name: "Port" })).toHaveValue(110);
    await user.type(screen.getByLabelText("Password"), "pw");
    await user.click(screen.getByRole("button", { name: "Test connection" }));
    expect(await screen.findByText("The server could not be reached.")).toBeInTheDocument();
  });

  it("offers the Gmail API in the server editor when discovery proposed it (R14)", async () => {
    const user = userEvent.setup();
    const env = createEnv();
    // A Google-hosted domain: the core proposes the Gmail API first, IMAP as an alternative.
    const imap = manualCandidate("ada@example.org");
    env.transport.data.discovery["example.org"] = [
      { ...imap, source: "provider", incoming: GMAIL_PROPOSAL, outgoing: null },
      { ...imap, source: "ispdb" },
    ];
    renderNode(widget("account-setup"), env);
    await user.type(screen.getByRole("textbox", { name: "Email address" }), "ada@example.org");
    await user.click(screen.getByRole("button", { name: "Continue" }));
    await user.click(await screen.findByRole("radio", { name: /imap\.example\.org/ }));
    await user.click(screen.getByRole("button", { name: "Edit server settings" }));
    // Gmail API as proposed, then the IMAP proposal again.
    await expectGmailSwitch(user, "imap.example.org");
  });

  it("never preselects unverified settings and warns about them", async () => {
    const user = userEvent.setup();
    const env = createEnv();
    const forged: DiscoveredAccount = {
      ...manualCandidate("ada@forged.example"),
      source: "autoconfig",
      provider_name: "Forged Mail",
      incoming: {
        ...manualCandidate("ada@forged.example").incoming,
        server: { ...manualCandidate("x@attacker.example").incoming.server },
      },
      warnings: ["insecure-source", "foreign-hosts"],
    };
    const srv: DiscoveredAccount = { ...manualCandidate("ada@forged.example"), source: "srv" };
    // Even when a source ranked it first, the verified proposal is chosen.
    env.transport.data.discovery["forged.example"] = [forged, srv];
    const { container } = renderNode(widget("account-setup"), env);
    await user.type(screen.getByRole("textbox", { name: "Email address" }), "ada@forged.example");
    await user.click(screen.getByRole("button", { name: "Continue" }));
    const trusted = await screen.findByRole("radio", { name: /DNS records of the domain/ });
    expect(trusted).toBeChecked();
    expect(screen.queryByText("Forged Mail")).toBeNull();
    const warnings = container.querySelectorAll('[data-part="account-setup.candidate.warning"]');
    expect([...warnings].map((w) => w.getAttribute("data-warning"))).toEqual([
      "insecure-source",
      "foreign-hosts",
    ]);
    expect(screen.queryByRole("alert")).toBeNull();

    // Choosing the unverified one shows its servers and a warning.
    await user.click(screen.getByRole("radio", { name: /Received without encryption/ }));
    expect(screen.getByRole("alert")).toHaveTextContent("could not be verified");

    // With nothing else found, it is shown for editing, with the warning.
    env.transport.data.discovery["forged.example"] = [forged];
    await user.click(screen.getByRole("button", { name: "Back" }));
    await user.click(screen.getByRole("button", { name: "Continue" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("could not be verified");
    const incoming = screen.getByRole("group", { name: "Incoming mail" });
    expect(within(incoming).getByRole("textbox", { name: "Server" })).toHaveValue(
      "imap.attacker.example",
    );
    expect(preferredCandidate([forged, srv])).toBe(1);
    expect(preferredCandidate([forged])).toBe(0);
    expect(preferredCandidate([])).toBe(0);
  });

  it.each([
    ["windows", 1],
    ["linux", 0],
  ] as const)(
    "offers the Windows sign-in for a sign-in prompt only on Windows (%s, ADR 0202)",
    async (os, buttons) => {
      const user = userEvent.setup();
      const env = createEnv();
      if (os !== "windows") onPlatform(env, os);
      const send = env.transport.send.bind(env.transport);
      vi.spyOn(env.transport, "send").mockImplementation(async (request) => {
        const response = await send(request);
        return response.type === "Discovered"
          ? {
              ...response,
              exchange: {
                prompt: {
                  kind: "needs-login",
                  host: "autodiscover.example.com",
                  localized: {
                    id: "exchange-autodiscover-needs-login",
                    args: { host: "autodiscover.example.com" },
                  },
                },
                display_name: null,
                mailboxes: [],
              },
            }
          : response;
      });
      renderNode(widget("account-setup"), env);
      await user.type(screen.getByRole("textbox", { name: "Email address" }), "ada@example.com");
      await user.click(screen.getByRole("button", { name: "Continue" }));
      expect(await screen.findByRole("alert")).toHaveTextContent(
        "autodiscover.example.com asks you to sign in",
      );
      expect(
        screen.queryAllByRole("button", { name: "Look again with my Windows sign-in" }),
      ).toHaveLength(buttons);
    },
  );

  it("builds configurations and secrets", () => {
    const candidate = manualCandidate("ada@x.example");
    const config = configFrom(candidate, "ada@x.example", " ");
    expect(config).toMatchObject({ id: "", name: "ada@x.example", enabled: true });
    expect(config.identities[0]).toMatchObject({ email: "ada@x.example", name: null });
    const oauth = withAccountSignIn(config, { kind: "oauth2", provider: "microsoft" });
    expect(accountSignIn(oauth)).toEqual({ kind: "oauth2", provider: "microsoft" });
    expect(oauth.outgoing?.server.auth).toMatchObject({
      method: "oauth2",
      username: "ada@x.example",
    });
    expect(secretsFor(oauth, "", null)).toEqual([]);
    expect(secretsFor(oauth, "", "f1").map((s) => s.value)).toEqual([
      { kind: "oauth2", flow_id: "f1" },
      { kind: "oauth2", flow_id: "f1" },
    ]);
    expect(secretsFor({ ...config, outgoing: null }, "pw", null)).toHaveLength(1);
    expect(defaultPort("smtp", "starttls")).toBe(587);
    const custom = withTls("imap", { ...candidate.incoming.server, port: 1993 }, "starttls");
    expect(custom.port).toBe(1993);
    const pop = withProtocol(candidate.incoming, "pop3");
    expect(pop).toMatchObject({ protocol: "pop3", server: { port: 995 } });
    expect(withProtocol(pop, "pop3")).toBe(pop);
    // R14: the setup's protocol switch, the Gmail API as discovery proposed it.
    const proposals = [{ ...candidate, incoming: GMAIL_PROPOSAL, outgoing: null }];
    // R15 (ADR 0281): without a proposal, the API's own host, port and Google sign-in.
    const unproposed = withSetupProtocol(config, "gmail", [candidate]);
    expect(unproposed.incoming).toEqual(gmailIncoming("ada@x.example"));
    expect(unproposed.incoming.server).toMatchObject({
      host: GMAIL_API_HOST,
      port: defaultPort("gmail", "implicit"),
      tls: "implicit",
    });
    expect(unproposed.outgoing).toBeNull();
    expect(accountSignIn(unproposed)).toEqual({ kind: "oauth2", provider: "google" });
    const gmail = withSetupProtocol(config, "gmail", proposals);
    expect(gmail.incoming).toEqual(GMAIL_PROPOSAL);
    expect(gmail.outgoing).toBeNull();
    expect(accountSignIn(gmail)).toEqual({ kind: "oauth2", provider: "google" });
    expect(withSetupProtocol(gmail, "gmail", proposals)).toBe(gmail);
    // Back without an IMAP / POP3 proposal: the guess.
    expect(withSetupProtocol(gmail, "pop3", proposals)).toMatchObject({
      incoming: { protocol: "pop3", server: { host: "imap.x.example", port: 995 } },
      outgoing: candidate.outgoing,
    });
    expect(withSetupProtocol(config, "pop3", proposals).incoming).toEqual(pop);
    // R15 review: the "Settings found" radios mark only a proposal of the
    // server being edited.
    expect(markedProposal([candidate], 0, config.incoming)).toBe(0);
    expect(markedProposal([candidate], 0, unproposed.incoming)).toBe(-1);
    expect(markedProposal([candidate, ...proposals], 0, gmail.incoming)).toBe(1);
    expect(markedProposal([], 0, config.incoming)).toBe(-1);
  });
});

describe("account-settings", () => {
  it("edits an account and its identities", async () => {
    const user = userEvent.setup();
    const env = createEnv();
    renderSettings(env, "account-settings");
    const list = await screen.findByRole("list", { name: "Accounts" });
    await user.click(await within(list).findByRole("button", { name: /Work/ }));
    const name = screen.getByRole("textbox", { name: "Account name" });
    expect(name).toHaveValue("Work");
    await user.clear(name);
    await user.type(name, "Office");
    await user.click(screen.getByRole("button", { name: "Add identity" }));
    const addresses = screen.getAllByRole("textbox", { name: "Sender address" });
    expect(addresses).toHaveLength(2);
    expect(screen.getByRole("alert")).toHaveTextContent(
      "Every identity needs a valid email address.",
    );
    expect(screen.getByRole("button", { name: "Save" })).toBeDisabled();
    await user.type(must(addresses[1]), "sales@work.example");
    await user.type(must(screen.getAllByRole("textbox", { name: "Signature" })[1]), "Sales");
    await user.type(screen.getByLabelText("New password"), "new-secret");
    expect(env.transport.requests.some((r) => r.type === "UpdateAccount")).toBe(false);
    await saveSettingsDone(user);
    expect(await screen.findByText("Settings saved.")).toBeInTheDocument();
    const update = env.transport.requests.find((r) => r.type === "UpdateAccount");
    expect(update).toMatchObject({
      config: { id: "acc-work", name: "Office" },
      secrets: [
        { endpoint: "incoming", value: { kind: "password", password: "new-secret" } },
        { endpoint: "outgoing", value: { kind: "password", password: "new-secret" } },
      ],
    });
    const identities = update?.type === "UpdateAccount" ? update.config.identities : [];
    expect(identities[1]).toMatchObject({
      id: "sales@work.example",
      account_id: "acc-work",
      signature: { text: "Sales" },
    });
    await waitFor(() =>
      expect(within(list).getByRole("button", { name: /Office/ })).toBeInTheDocument(),
    );
  });

  it("removes an account after confirmation and opens setup for new ones", async () => {
    const { user, env } = await accountSettings();
    await user.click(screen.getByRole("button", { name: "Remove account…" }));
    // R6: a destructive confirmation; Cancel has the focus.
    const question = await settingsQuestion();
    expect(question).toHaveAccessibleName("Remove account");
    expect(within(question).getByText("Remove the account “Personal”?")).toBeInTheDocument();
    await waitFor(() => {
      expect(within(question).getByRole("button", { name: "Cancel" })).toHaveFocus();
    });
    await user.keyboard("{Enter}");
    await waitFor(() => {
      expect(env.store.getState().windows).toEqual([]);
    });
    expect(env.transport.data.accounts.map((a) => a.id)).toEqual(["acc-personal", "acc-work"]);
    await user.click(screen.getByRole("button", { name: "Remove account…" }));
    await confirmSettingsQuestion(user, "Remove account");
    await waitFor(() =>
      expect(screen.getByRole("textbox", { name: "Account name" })).toHaveValue("Work"),
    );
    expect(env.transport.data.accounts.map((a) => a.id)).toEqual(["acc-work"]);
    await user.click(screen.getByRole("button", { name: "Add account" }));
    expect(env.store.getState().windows).toEqual(["account-setup"]);
  });

  it("asks before another account shows while one has unsaved changes", async () => {
    const { user, env } = await accountSettings();
    const name = screen.getByRole("textbox", { name: "Account name" });
    await user.type(name, " mail");
    expect(saveBar()).not.toBeNull();
    const list = screen.getByRole("list", { name: "Accounts" });
    await user.click(within(list).getByRole("button", { name: /Work/ }));
    const prompt = await screen.findByRole("dialog", { name: "Unsaved changes" });
    // Save from the prompt: the change is written, then Work shows.
    await user.click(within(prompt).getByRole("button", { name: "Save" }));
    await waitFor(() => {
      expect(screen.getByRole("textbox", { name: "Account name" })).toHaveValue("Work");
    });
    const update = env.transport.requests.find((r) => r.type === "UpdateAccount");
    expect(update).toMatchObject({ config: { id: "acc-personal", name: "Personal mail" } });
    expect(saveBar()).toBeNull();
  });

  it("edits the trusted receiving servers, with a suggestion to confirm", async () => {
    const user = userEvent.setup();
    const env = createEnv();
    env.transport.data.features.security.bySender = securityDemoBySender();
    renderSettings(env, "account-settings");
    const list = await screen.findByRole("list", { name: "Accounts" });
    await user.click(await within(list).findByRole("button", { name: /Work/ }));
    const field = screen.getByRole("textbox", { name: "Trusted receiving servers (authserv-id)" });
    expect(field).toHaveValue("");
    expect(field).toHaveAccessibleDescription(/only for results from these servers/);
    await user.click(screen.getByRole("button", { name: "Suggest from recent mail" }));
    await waitFor(() => expect(field).toHaveValue("imap.example.org"));
    expect(screen.getByRole("status")).toHaveTextContent(/Compare it with the source/);
    // Nothing is trusted until the user saves.
    expect(env.transport.requests.some((r) => r.type === "UpdateAccount")).toBe(false);
    await user.type(field, ", mx2.work.example");
    await saveSettingsDone(user);
    expect(await screen.findByText("Settings saved.")).toBeInTheDocument();
    const update = env.transport.requests.find((r) => r.type === "UpdateAccount");
    expect(update?.type === "UpdateAccount" && update.config.authserv_ids).toEqual([
      "imap.example.org",
      "mx2.work.example",
    ]);
    // A second suggestion does not add the id twice.
    await user.click(screen.getByRole("button", { name: "Suggest from recent mail" }));
    await waitFor(() =>
      expect(screen.getByRole("status")).toHaveTextContent(/Compare it with the source/),
    );
    expect(
      screen.getByRole("textbox", { name: "Trusted receiving servers (authserv-id)" }),
    ).toHaveValue("imap.example.org mx2.work.example");
  });

  it("says when recent mail suggests no receiving server", async () => {
    const { user } = await accountSettings();
    await user.click(screen.getByRole("button", { name: "Suggest from recent mail" }));
    expect(
      await screen.findByText("Your recent mail names no receiving server Nail could suggest."),
    ).toBeInTheDocument();
    expect(parseAuthservIds(" a.example,b.example  a.example ")).toEqual([
      "a.example",
      "b.example",
    ]);
  });

  it("shows POP3 options for POP3 accounts", async () => {
    const env = createEnv();
    const personal = must(env.transport.data.accountsConfig.accounts[0]);
    personal.incoming = withProtocol(personal.incoming, "pop3");
    renderNode(widget("account-settings"), env);
    expect(
      await screen.findByRole("checkbox", { name: "Keep messages on the server" }),
    ).toBeChecked();
    expect(screen.queryByLabelText(/Check for new mail every/)).toBeNull();
  });

  it("keeps Gmail API accounts Gmail and edits their polling", async () => {
    // Review M3b: the protocol select showed "IMAP" for a Gmail account and
    // turned it into an IMAP account when touched.
    const user = userEvent.setup();
    const env = createEnv();
    const personal = must(env.transport.data.accountsConfig.accounts[0]);
    personal.incoming = {
      protocol: "gmail",
      server: { ...personal.incoming.server, host: GMAIL_API_HOST, port: 443 },
      options: { poll_interval_secs: null, max_poll_interval_secs: null },
    };
    expect(protocolChoices(personal.incoming).map((c) => c.value)).toEqual(["gmail"]);
    renderSettings(env, "account-settings");
    const protocol = await screen.findByRole("combobox", { name: "Protocol" });
    expect(protocol).toHaveValue("gmail");
    expect(
      within(protocol)
        .getAllByRole("option")
        .map((o) => o.textContent),
    ).toEqual(["Gmail API"]);
    expect(screen.queryByLabelText(/Check for new mail every/)).toBeNull();
    await user.type(
      screen.getByRole("spinbutton", { name: "Shortest check interval (seconds)" }),
      "20",
    );
    await user.type(
      screen.getByRole("spinbutton", { name: "Longest check interval (seconds)" }),
      "600",
    );
    await saveSettingsDone(user);
    expect(await screen.findByText("Settings saved.")).toBeInTheDocument();
    const update = env.transport.requests.find((r) => r.type === "UpdateAccount");
    expect(update?.type === "UpdateAccount" && update.config.incoming).toMatchObject({
      protocol: "gmail",
      options: { poll_interval_secs: 20, max_poll_interval_secs: 600 },
    });
    // IMAP / POP3 accounts still switch between each other.
    expect(protocolChoices(withProtocol(personal.incoming, "imap")).map((c) => c.value)).toEqual([
      "imap",
      "pop3",
    ]);
  });

  it("lists problems", () => {
    const env = createEnv();
    const config = structuredClone(must(env.transport.data.accountsConfig.accounts[0]));
    expect(accountProblems(config)).toEqual([]);
    config.email = "x";
    config.incoming.server.host = "";
    config.identities = [];
    expect(accountProblems(config)).toEqual([
      "settings-error-email",
      "settings-error-host",
      "settings-error-no-identity",
    ]);
    expect(newIdentity("a")).toMatchObject({ id: "", account_id: "a" });
  });
});

describe("virtual-account-editor", () => {
  it("creates a virtual account with a folder mapping and a domain rule", async () => {
    const user = userEvent.setup();
    const env = createEnv();
    renderSettings(env, "virtual-account-editor");
    expect(await screen.findByText(/No virtual accounts yet/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "New virtual account" }));
    // R6: the new virtual account is created by the page's Save.
    expect(saveBar()).toBeNull();
    await user.type(screen.getByRole("textbox", { name: "Name" }), "Everything");
    expect(screen.getByRole("checkbox", { name: "Personal" })).toBeChecked();
    expect(screen.getByRole("checkbox", { name: /Merge Inbox, Sent/ })).toBeChecked();

    await user.click(screen.getByRole("button", { name: "Add merged folder" }));
    await user.type(screen.getByRole("textbox", { name: "Folder name" }), "Receipts");
    await user.click(screen.getByRole("button", { name: "Add folder" }));
    // The source's folder is a folder picker: browse the account's tree and pick.
    await user.click(screen.getByRole("button", { name: "Show choices for Folder" }));
    await user.click(await screen.findByRole("treeitem", { name: /Receipts/ }));
    expect(screen.getByRole("combobox", { name: "Folder" })).toHaveValue("Inbox/Receipts");

    fireEvent.change(screen.getByRole("combobox", { name: "Identity for new messages" }), {
      target: { value: "ada@work.example" },
    });
    await user.click(screen.getByRole("button", { name: "Add rule" }));
    await user.type(screen.getByRole("textbox", { name: "Recipients" }), "*@client.example");
    fireEvent.change(screen.getByRole("combobox", { name: "Send as" }), {
      target: { value: "ada@work.example" },
    });

    await saveSettingsDone(user);
    expect(await screen.findByText("Virtual account saved.")).toBeInTheDocument();
    expect(env.transport.data.accountsConfig.virtual_accounts).toEqual([
      {
        id: "everything",
        name: "Everything",
        members: ["acc-personal", "acc-work"],
        merge_roles: true,
        folder_mappings: [
          { name: "Receipts", sources: [{ account_id: "acc-personal", path: "Inbox/Receipts" }] },
        ],
        default_identity: "ada@work.example",
        identity_rules: [{ pattern: "*@client.example", identity: "ada@work.example" }],
      },
    ]);
    expect(await screen.findByRole("button", { name: "Everything" })).toHaveAttribute(
      "aria-pressed",
      "true",
    );
  });

  it("edits members and deletes a virtual account", async () => {
    const user = userEvent.setup();
    const env = createEnv();
    env.transport.data.accountsConfig.virtual_accounts.push({
      ...newVirtualAccount(["acc-personal", "acc-work"]),
      id: "both",
      name: "Both",
      default_identity: "ada@work.example",
    });
    renderSettings(env, "virtual-account-editor");
    await user.click(await screen.findByRole("checkbox", { name: "Work" }));
    await saveSettingsDone(user);
    await screen.findByText("Virtual account saved.");
    expect(env.transport.data.accountsConfig.virtual_accounts[0]).toMatchObject({
      members: ["acc-personal"],
      // The work identity left with the work account.
      default_identity: null,
    });
    await user.click(screen.getByRole("button", { name: "Delete virtual account…" }));
    expect(await settingsQuestion()).toHaveTextContent("Delete the virtual account “Both”?");
    await confirmSettingsQuestion(user, "Delete virtual account");
    await waitFor(() => {
      expect(env.transport.data.accountsConfig.virtual_accounts).toEqual([]);
    });
  });

  it("validates and prunes", () => {
    const va = newVirtualAccount([]);
    expect(virtualProblems(va)).toEqual(["virtual-error-name", "virtual-error-members"]);
    const identities = [
      { id: "p", account_id: "a" },
      { id: "w", account_id: "b" },
    ] as unknown as Parameters<typeof pruneToMembers>[1];
    const pruned = pruneToMembers(
      {
        ...va,
        name: "X",
        members: ["a"],
        default_identity: "w",
        folder_mappings: [{ name: "M", sources: [{ account_id: "b", path: "x" }] }],
        identity_rules: [{ pattern: "*@x", identity: "w" }],
      },
      identities,
    );
    expect(pruned).toMatchObject({ default_identity: null, identity_rules: [] });
    expect(virtualProblems(pruned)).toEqual(["virtual-error-mapping"]);
  });
});

describe("form helpers", () => {
  it("know the default ports", () => {
    expect(defaultPort("pop3", "implicit")).toBe(995);
    expect(defaultPort("imap", "plaintext")).toBe(143);
  });
});
