/**
 * The label window over a whole list (R12, ADR 0272): the core counts the
 * tag states (`GetTagStates`), so "select all" shows checked, mixed and
 * unchecked labels for mail the UI never loaded; applying asks once, as
 * before, and acts on the mail the states counted (their `as_of` mark).
 */
import { act, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { listSelectionFor } from "../../actions/mailTargets";
import type { MessageTarget } from "../../api/generated";
import { countTagStates } from "../../api/tagStates";
import { createEnv, renderWithProviders, type Env } from "../../test/harness";
import { actionContext, requestsOf, selectCached } from "../../test/env";
import { must } from "../../test/must";
import { actions, dialogs } from "../gmail";
import { GMAIL_ACCOUNT, GMAIL_FOLDERS, seedGmailDemo } from "../gmail/mockSeed";
import { APPLY_LABELS_DIALOG } from "../gmail/names";
import { answerBulk, BULK_CONFIRM_DIALOG } from "./bulk";

const INBOX = GMAIL_FOLDERS.inbox;

/** The Gmail demo with its whole Inbox selected ("select all"). */
function selectWholeInbox(): Env {
  const env = createEnv();
  seedGmailDemo(env.transport.data);
  env.transport.data.behaviour.workMs = 0;
  env.store.getState().selectAccount(GMAIL_ACCOUNT);
  // The focused row: the window names it and knows its account.
  selectCached(env, must(env.transport.data.messages.find((m) => m.folder_id === INBOX)));
  const selection = listSelectionFor(env.store);
  act(() => {
    selection.getState().setScope({ conversations: false, folderId: INBOX });
    selection.getState().setList({ source: "messages", folder_id: INBOX });
    selection.getState().selectAll();
  });
  return env;
}

/** Opens the apply-labels window on the current targets; its `close`. */
async function openApplyLabels(env: Env) {
  await actions["gmail.apply-labels"]?.run(actionContext(env), []);
  const Apply = must(dialogs[APPLY_LABELS_DIALOG]);
  const close = vi.fn();
  renderWithProviders(<Apply name={APPLY_LABELS_DIALOG} close={close} />, env);
  return close;
}

/** What the core counts over the Inbox (the rule the mock shares with it). */
function inboxStates(env: Env) {
  const inbox = env.transport.data.messages.filter((m) => m.folder_id === INBOX);
  return countTagStates(
    inbox.map((m) => m.tags),
    null,
  );
}

describe("label window over a whole list", () => {
  it("shows the core's tag states and applies the change with their mark", async () => {
    const user = userEvent.setup();
    const env = selectWholeInbox();
    // Travel is on some of the Inbox's mail, Receipts too; Old newsletters on none.
    const counted = inboxStates(env);
    const mixed = counted.tags.find((s) => s.tag === "travel");
    expect(mixed?.mark).toBe("some");
    expect(counted.tags.find((s) => s.tag === "old newsletters")).toBeUndefined();
    const close = await openApplyLabels(env);

    // The window asks the core for the states of the list target.
    await waitFor(() => {
      expect(requestsOf(env, "GetTagStates")).toHaveLength(1);
    });
    const [asked] = requestsOf(env, "GetTagStates");
    expect(asked?.targets).toEqual([
      {
        kind: "list",
        list: { source: "messages", folder_id: INBOX },
        except: [],
        as_of: null,
      },
    ]);

    const spelling = must(mixed?.spellings[0]);
    const box = await screen.findByRole("checkbox", { name: spelling });
    await waitFor(() => {
      expect(box).toHaveAttribute("data-mixed", "true");
    });
    expect((box as HTMLInputElement).indeterminate).toBe(true);
    const none = screen.getByRole("checkbox", { name: "Old newsletters" });
    expect(none).not.toBeChecked();
    expect(none).not.toHaveAttribute("data-mixed");

    // Checking the mixed label adds it where it is missing, after one question.
    await user.click(box);
    expect(box).toBeChecked();
    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => {
      expect(env.store.getState().windows).toContain(BULK_CONFIRM_DIALOG);
    });
    act(() => {
      answerBulk(env.store, true);
    });
    await waitFor(() => {
      expect(close).toHaveBeenCalled();
    });
    const [apply] = requestsOf(env, "ApplyMailAction");
    expect(apply?.action).toEqual({ type: "tags", add: [spelling], remove: [] });
    const target = must(apply?.targets[0]) as Extract<MessageTarget, { kind: "list" }>;
    expect(target.kind).toBe("list");
    expect(target.as_of).not.toBeNull();
  });

  it("names the selection, not the focused row's subject (R12 review)", async () => {
    const env = selectWholeInbox();
    const focused = must(env.transport.data.messages.find((m) => m.folder_id === INBOX));
    await openApplyLabels(env);
    const count = inboxStates(env).messages;
    expect(count).toBeGreaterThan(1);
    expect(await screen.findByText(`Labels of ${String(count)} selected messages`)).toBeVisible();
    expect(screen.queryByText(`Labels of “${focused.subject}”`)).toBeNull();
  });

  it("closes without a change when nothing was decided", async () => {
    const user = userEvent.setup();
    const env = selectWholeInbox();
    const close = await openApplyLabels(env);
    await waitFor(() => {
      expect(requestsOf(env, "GetTagStates")).toHaveLength(1);
    });
    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => {
      expect(close).toHaveBeenCalled();
    });
    expect(requestsOf(env, "ApplyMailAction")).toHaveLength(0);
  });
});
