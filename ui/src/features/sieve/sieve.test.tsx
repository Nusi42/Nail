import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NodeView } from "../../layout/LayoutRenderer";
import { createEnv, renderWithProviders, widget, type Env } from "../../test/harness";
import { manageSieveIssues, placedRules } from "./model";
import { requestsOf } from "../../test/env";
import { chipsOf, pickOption } from "../../widgets/pickers/testing";
import { renderSettings, saveBar, saveSettingsDone } from "../settings/testing";

/** The bar's Save button (R6: disabled while a draft is invalid). */
function barSave(): HTMLElement | null {
  const bar = saveBar();
  return bar && within(bar).getByRole("button", { name: "Save" });
}

function withSieve(): Env {
  const env = createEnv();
  const work = env.transport.data.accountsConfig.accounts.find((a) => a.id === "acc-work");
  if (!work) throw new Error("no work account");
  work.sieve = { enabled: null, host: null, port: null, tls: null, script_name: null };
  return env;
}

describe("sieve model", () => {
  it("validates ManageSieve settings like the core", () => {
    expect(manageSieveIssues({ host: null, port: null, script_name: null })).toEqual([]);
    expect(manageSieveIssues({ host: "a b", port: 0, script_name: "x/y" })).toEqual([
      "host",
      "port",
      "script-name",
    ]);
    expect(manageSieveIssues({ host: "h", port: 4190, script_name: " " })).toEqual(["script-name"]);
    expect(manageSieveIssues({ host: "h", port: 4190, script_name: "a\u0007" })).toEqual([
      "script-name",
    ]);
    expect(manageSieveIssues({ host: "h", port: 1, script_name: "Nail rules" })).toEqual([]);
  });
});

describe("placedRules", () => {
  it("says which rules the server still runs in their old form", () => {
    const pending = { id: "sieve-reason-pending" };
    const kept = { rule_id: "kept", placement: "server" as const, reasons: [] };
    const fresh = { rule_id: "fresh", placement: "client" as const, reasons: [pending] };
    const edited = { rule_id: "edited", placement: "not-expressible" as const, reasons: [pending] };
    expect(placedRules({ rules: [kept, edited, fresh], stale_rules: [] })).toEqual([
      kept,
      edited,
      fresh,
    ]);
    const stale = (id: string, change: "edited" | "disabled" | "deleted") => ({
      rule_id: id,
      name: id,
      change,
    });
    expect(
      placedRules({
        rules: [kept, edited, fresh],
        stale_rules: [stale("edited", "edited"), stale("off", "disabled"), stale("no", "deleted")],
      }),
    ).toEqual([
      kept,
      { rule_id: "edited", placement: "server", reasons: [{ id: "sieve-stale-reason-edited" }] },
      fresh,
      { rule_id: "off", placement: "server", reasons: [{ id: "sieve-stale-reason-disabled" }] },
    ]);
  });
});

describe("sieve-status", () => {
  it("shows the state, uploads, previews the script and where rules run", async () => {
    const user = userEvent.setup();
    const env = withSieve();
    renderWithProviders(<NodeView node={widget("sieve-status")} path="t" />, env);
    const section = await screen.findByRole("region", { name: "Server-side rules" });
    await pickOption(user, section, "Account", /^Work/);
    expect(await within(section).findByText("Waiting to upload")).toBeVisible();
    await user.click(within(section).getByRole("button", { name: "Upload now" }));
    expect(await within(section).findByText("Up to date on the server")).toBeVisible();
    expect(within(section).getByText(/fileinto/)).toBeVisible();
    expect(within(section).getByText("roundcube")).toBeVisible();
    await user.click(within(section).getByRole("button", { name: "Show script" }));
    const script = await within(section).findByLabelText("Sieve script");
    expect(script).toHaveTextContent("require");
    const table = within(section).getByRole("table", { name: "Where your rules run" });
    expect(within(table).getAllByRole("row").length).toBeGreaterThan(1);
    expect(within(table).getByText("Server")).toBeVisible();
    expect(requestsOf(env, "SyncSieve")).toEqual([{ type: "SyncSieve", account_id: "acc-work" }]);
  });

  it("turns ManageSieve on for an account and validates the settings", async () => {
    const user = userEvent.setup();
    const env = createEnv();
    renderSettings(env, "sieve-status");
    const box = await screen.findByLabelText("Run rules on the server when possible");
    expect(box).not.toBeChecked();
    await user.click(box);
    await user.type(screen.getByLabelText("Server"), "sieve example");
    expect(await screen.findByRole("alert")).toHaveTextContent("without spaces");
    expect(barSave()).toBeDisabled();
    await user.clear(screen.getByLabelText("Server"));
    expect(requestsOf(env, "UpdateAccount")).toEqual([]);
    await saveSettingsDone(user);
    expect(requestsOf(env, "UpdateAccount")).toHaveLength(1);
    expect(requestsOf(env, "UpdateAccount")[0]?.config.sieve).toEqual({
      enabled: true,
      host: null,
      port: null,
      tls: null,
      script_name: null,
    });
  });

  it("shows failures with the core's text", async () => {
    const env = withSieve();
    env.transport.data.features.sieve.failWith = "network";
    renderWithProviders(<NodeView node={widget("sieve-status")} path="t" />, env);
    const section = await screen.findByRole("region", { name: "Server-side rules" });
    await pickOption(userEvent.setup(), section, "Account", /^Work/);
    expect(await within(section).findByText("Upload failed")).toBeVisible();
    expect(within(section).getAllByRole("alert").length).toBeGreaterThan(0);
  });
});

describe("rules in their old form", () => {
  it("names them while uploads fail and drops the notice after an upload", async () => {
    const user = userEvent.setup();
    const env = withSieve();
    const { sieve, rules } = env.transport.data.features;
    const [sample] = rules.rules;
    if (!sample) throw new Error("the mock has no rule");
    const rule = (id: string, name: string) => ({
      ...sample,
      id,
      name,
      enabled: true,
      scope: [],
      triggers: [{ type: "arrival" as const }],
    });
    rules.rules = [rule("lists", "Lists"), rule("ads", "Ads"), rule("bills", "Bills")];
    await env.transport.send({ type: "SyncSieve", account_id: "acc-work" });
    sieve.failWith = "network";
    rules.rules = [
      { ...rule("lists", "Lists"), actions: [] },
      { ...rule("ads", "Ads"), enabled: false },
    ];
    renderWithProviders(<NodeView node={widget("sieve-status")} path="t" />, env);
    const section = await screen.findByRole("region", { name: "Server-side rules" });
    await pickOption(user, section, "Account", /^Work/);
    const lists = await within(section).findByText(/“Lists”: you edited it/);
    const notice = lists.closest<HTMLElement>('[role="status"]');
    if (!notice) throw new Error("the notice is no live region");
    expect(
      within(notice)
        .getAllByRole("listitem")
        .map((i) => i.textContent),
    ).toEqual([
      "“Lists”: you edited it, but the server still runs the version from before.",
      "“Ads”: you switched it off, but the server still runs it.",
      "“Bills”: you deleted it, but the server still runs it.",
    ]);
    const row = within(section).getByRole("row", { name: /^Ads/ });
    expect(row).toHaveTextContent("Server");
    expect(row).toHaveTextContent("The rule is switched off, but the server still runs it.");

    sieve.failWith = null;
    await user.click(within(section).getByRole("button", { name: "Upload now" }));
    expect(await within(section).findByText("Up to date on the server")).toBeVisible();
    expect(within(section).queryByText(/the server still runs/)).toBeNull();
  });
});

describe("vacation-editor", () => {
  it("validates, saves and reloads a vacation reply", async () => {
    const user = userEvent.setup();
    const env = withSieve();
    renderSettings(env, "vacation-editor");
    const section = await screen.findByRole("region", { name: "Vacation reply" });
    await pickOption(user, section, "Account", /^Work/);
    await user.click(await within(section).findByLabelText("Send a vacation reply"));
    expect(await within(section).findByRole("alert")).toHaveTextContent("Write the reply text.");
    expect(barSave()).toBeDisabled();
    await user.type(within(section).getByLabelText("Message"), "Back on Monday.");
    // "Also my addresses": chips; a comma ends one, leaving the field ends the last.
    const addresses = within(section).getByRole("combobox", { name: "Also my addresses" });
    await user.type(addresses, "me@work.example, x");
    expect(chipsOf(section, "Also my addresses")).toEqual(["me@work.example"]);
    await user.tab();
    expect(chipsOf(section, "Also my addresses")).toEqual(["me@work.example", "x"]);
    expect(await within(section).findByRole("alert")).toHaveTextContent("not an email address");
    expect(barSave()).toBeDisabled();
    await user.click(within(section).getByRole("button", { name: "Remove x" }));
    expect(chipsOf(section, "Also my addresses")).toEqual(["me@work.example"]);
    expect(requestsOf(env, "UpdateVacation")).toEqual([]);
    await saveSettingsDone(user);
    expect(await within(section).findByRole("status")).toHaveTextContent("Saved.");
    expect(requestsOf(env, "UpdateVacation")[0]).toMatchObject({
      account_id: "acc-work",
      settings: { enabled: true, body: "Back on Monday.", addresses: ["me@work.example"] },
    });
  });

  it("offers only the account's own addresses for Reply from and Also my addresses", async () => {
    const user = userEvent.setup();
    const env = withSieve();
    const work = env.transport.data.accountsConfig.accounts.find((a) => a.id === "acc-work");
    const own = (work?.identities ?? []).map((i) => i.email);
    expect(own.length).toBeGreaterThan(0);
    renderWithProviders(<NodeView node={widget("vacation-editor")} path="t" />, env);
    const section = await screen.findByRole("region", { name: "Vacation reply" });
    await pickOption(user, section, "Account", /^Work/);
    for (const field of ["Reply from", "Also my addresses"]) {
      await user.click(
        await within(section).findByRole("button", { name: `Show choices for ${field}` }),
      );
      const list = await within(section).findByRole("listbox", { name: `Choices for ${field}` });
      const offered = within(list)
        .getAllByRole("option")
        .map((o) => o.textContent);
      expect(offered).toHaveLength(own.length);
      for (const [i, email] of own.entries()) expect(offered[i]).toContain(email);
      await user.keyboard("{Escape}");
    }
    // Other people's addresses are never asked for.
    expect(requestsOf(env, "SuggestAddresses")).toEqual([]);
  });

  it("asks to turn server rules on when the account has none", async () => {
    const env = createEnv();
    renderWithProviders(<NodeView node={widget("vacation-editor")} path="t" />, env);
    expect(await screen.findByText(/Turn on server-side rules/)).toBeVisible();
  });
});
