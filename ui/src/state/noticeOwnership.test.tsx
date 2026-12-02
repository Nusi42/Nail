/**
 * R11: a notice belongs to the view it appeared in (`useNoticeOwnership`).
 * Switching views ends it in its store; coming back shows nothing.
 */
import { act, screen } from "@testing-library/react";
import { createEnv, renderWithProviders } from "../test/harness";
import { MailActionToast } from "../features/mail-actions/Toast";
import { mailActionsStoreFor } from "../features/mail-actions/store";
import { undoNoticeStoreFor } from "../features/undo/store";
import { UndoNoticeToast } from "../features/undo/Notice";
import { pimStoreFor } from "../features/pim/store";
import { TextToast } from "../features/pim/TextToast";

describe("notices belong to their view", () => {
  it("ends a mail-action notice when the view changes and never brings it back", () => {
    const env = createEnv({ state: { activeView: "mail" } });
    renderWithProviders(<MailActionToast />, env);
    const store = mailActionsStoreFor(env.store);
    act(() => {
      store
        .getState()
        .show({ kind: "note", message: { id: "mail-menus-link-copied" }, batchId: null });
    });
    expect(screen.getByRole("status", { hidden: true })).toHaveTextContent("Link address copied.");
    act(() => {
      env.store.getState().setActiveView("tasks");
    });
    expect(store.getState().notice).toBeNull();
    expect(screen.queryByRole("status", { hidden: true })).toBeNull();
    act(() => {
      env.store.getState().setActiveView("mail");
    });
    expect(screen.queryByRole("status", { hidden: true })).toBeNull();
  });

  it("keeps a notice raised in the view now shown", () => {
    const env = createEnv({ state: { activeView: "mail" } });
    renderWithProviders(<UndoNoticeToast />, env);
    act(() => {
      env.store.getState().setActiveView("tasks");
    });
    const store = undoNoticeStoreFor(env.store);
    act(() => {
      store.getState().show({ kind: "undone", source: "pim", text: { id: "mail-actions-undone" } });
    });
    expect(store.getState().notice?.kind).toBe("undone");
    // The same view chosen again is no switch.
    act(() => {
      env.store.getState().setActiveView("tasks");
    });
    expect(store.getState().notice?.kind).toBe("undone");
    act(() => {
      env.store.getState().setActiveView("mail");
    });
    expect(store.getState().notice).toBeNull();
  });

  it("follows the start view while none was chosen", () => {
    const env = createEnv({ state: { activeView: null } });
    renderWithProviders(<MailActionToast />, env);
    const store = mailActionsStoreFor(env.store);
    act(() => {
      store.getState().show({ kind: "undone" });
    });
    // The layout's start view is Mail: choosing it is no switch.
    act(() => {
      env.store.getState().setActiveView("mail");
    });
    expect(store.getState().notice?.kind).toBe("undone");
    act(() => {
      env.store.getState().setActiveView("calendar");
    });
    expect(store.getState().notice).toBeNull();
  });

  it("ends the PIM toast of a refused write", () => {
    const env = createEnv({ state: { activeView: "calendar" } });
    const pim = pimStoreFor(env.store);
    act(() => {
      pim.getState().pushToast({ kind: "problem", id: "p1", message: { id: "common-error" } });
    });
    renderWithProviders(<TextToast id="p1" kind="problem" role="alert" text="Refused" />, env);
    expect(pim.getState().toasts).toHaveLength(1);
    act(() => {
      env.store.getState().setActiveView("contacts");
    });
    expect(pim.getState().toasts).toEqual([]);
  });
});
