import { createServer, connect, type Server, type Socket } from "node:net";
import { readFileSync } from "node:fs";
import path from "node:path";
import { expect, test } from "@playwright/test";
import { control, nailPerTest } from "../support/nail";
import {
  deleteRule,
  newRuleFromText,
  openRulesWindow,
  openWorkInbox,
  ruleInList,
  saveRule,
} from "../support/rules";
import { saveSettings } from "../support/settings";
import { closeWindow, openSettingsTab } from "../support/views";

/**
 * V1 (ADR 0285): while the ManageSieve server cannot be reached, Settings →
 * Server rules names the rules the server still runs in their old form; the
 * notice goes with the next successful upload. The ManageSieve server is reached
 * through a relay the test can switch off.
 */

const server = nailPerTest({ seed: "demo-multi" });

/** A TCP relay on a free loopback port to `target`; `down` refuses connections, `up` relays again. */
class Relay {
  private server: Server | null = null;
  private readonly sockets = new Set<Socket>();
  port = 0;

  constructor(private readonly target: number) {}

  async up(): Promise<void> {
    const relay = createServer((client) => {
      const upstream = connect(this.target, "127.0.0.1");
      for (const socket of [client, upstream]) {
        this.sockets.add(socket);
        socket.on("close", () => this.sockets.delete(socket));
      }
      client.on("error", () => upstream.destroy());
      upstream.on("error", () => client.destroy());
      client.pipe(upstream).pipe(client);
    });
    // The first start takes a free port, a later one the same again.
    await new Promise<void>((resolve, reject) => {
      relay.once("error", reject);
      relay.listen(this.port, "127.0.0.1", resolve);
    });
    const address = relay.address();
    if (address === null || typeof address === "string") throw new Error("the relay has no port");
    this.port = address.port;
    this.server = relay;
  }

  async down(): Promise<void> {
    const relay = this.server;
    this.server = null;
    if (relay === null) return;
    const closed = new Promise<void>((resolve) => {
      relay.close(() => {
        resolve();
      });
    });
    for (const socket of this.sockets) socket.destroy();
    await closed;
  }
}

/** The ManageSieve port of the seed's `accounts.kdl`. */
function managesievePort(): number {
  const kdl = readFileSync(path.join(server.configDir, "accounts.kdl"), "utf8");
  const port = /^\s*sieve .*\bport=(\d+)/m.exec(kdl)?.[1];
  if (port === undefined) throw new Error("accounts.kdl has no sieve port");
  return Number(port);
}

const nailScript = async () =>
  (
    await control<{ scripts: { name: string; content: string }[] }>(server, "sieve-scripts")
  ).scripts.find((s) => s.name === "nail")?.content ?? "";

/** A subject condition as the script has it (its comments name the rules). */
const subjectTest = (text: string) => `"subject" "${text}"`;

const rule = (name: string, subject: string) =>
  `rule "${name}" trigger="arrival" {\n    when {\n        subject contains="${subject}"\n    }\n    then {\n        archive\n    }\n}\n`;

test("rules the server still runs in their old form are named until the upload succeeds", async ({
  page,
}) => {
  const relay = new Relay(managesievePort());
  await relay.up();
  try {
    await openWorkInbox(page, server);
    let rules = await openRulesWindow(page);
    for (const [name, subject] of [
      ["Receipts", "receipt"],
      ["Tickets", "ticket"],
      ["Parcels", "parcel"],
    ] as const) {
      const editor = await newRuleFromText(rules, rule(name, subject));
      await editor.getByRole("radio", { name: "Editor" }).click();
      await saveRule(editor);
    }
    await closeWindow(rules);

    // The rules run on the server.
    const settings = await openSettingsTab(page, "Server rules");
    const section = settings.locator('[data-part="sieve-status"]');
    await section.getByRole("checkbox", { name: "Run rules on the server when possible" }).check();
    await section.getByRole("spinbutton", { name: "Port" }).fill(String(relay.port));
    await saveSettings(page);
    await expect(section.getByText("Up to date on the server")).toBeVisible({ timeout: 20_000 });
    const notice = section.locator('[data-part="sieve-status.stale"]');
    await expect(notice).toHaveCount(0);

    // The server cannot be reached: one rule is edited, one switched off, one deleted.
    await relay.down();
    rules = await openRulesWindow(page);
    const editor = rules.getByRole("form", { name: "Rule" });
    await ruleInList(rules, "Receipts").click();
    await editor.getByRole("radio", { name: "Text" }).click();
    await editor
      .getByRole("textbox", { name: "The rule in rules.kdl syntax" })
      .fill(rule("Receipts", "invoice"));
    await editor.getByRole("radio", { name: "Editor" }).click();
    await saveRule(editor);
    await ruleInList(rules, "Tickets").click();
    await editor.getByRole("switch", { name: "On" }).click();
    await saveRule(editor);
    await deleteRule(rules, "Parcels");
    await closeWindow(rules);

    await openSettingsTab(page, "Server rules");
    await expect(section.getByText("Upload failed")).toBeVisible({ timeout: 20_000 });
    await expect(notice.getByRole("listitem")).toHaveText([
      "“Receipts”: you edited it, but the server still runs the version from before.",
      "“Tickets”: you switched it off, but the server still runs it.",
      "“Parcels”: you deleted it, but the server still runs it.",
    ]);
    const row = section.getByRole("row", { name: /^Receipts/ });
    await expect(row.getByRole("cell").first()).toHaveText("Server");
    await expect(row).toContainText("The server still runs the version from before");
    await expect(section.getByRole("row", { name: /^Tickets/ })).toContainText("switched off");
    await expect(section.getByRole("row", { name: /^Parcels/ })).toHaveCount(0);
    expect(await nailScript()).toContain(subjectTest("receipt"));

    // Back again: the next upload ends it.
    await relay.up();
    await section.getByRole("button", { name: "Upload now" }).click();
    await expect(section.getByText("Up to date on the server")).toBeVisible({ timeout: 20_000 });
    await expect(notice).toHaveCount(0);
    const script = await nailScript();
    expect(script).toContain(subjectTest("invoice"));
    expect(script).not.toContain(subjectTest("receipt"));
    expect(script).not.toContain(subjectTest("ticket"));
    expect(script).not.toContain(subjectTest("parcel"));
  } finally {
    await relay.down();
  }
});
