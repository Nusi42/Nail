/**
 * The menu editor (R10, ADR 0264): the window `menu-editor`, a tool window
 * (ADR 0239 rule 4) that writes every change at once — Undo / Redo step
 * through the layout history, "Reset to default" sends `reset-menu`, × closes.
 *
 * - A picker chooses the menu (`menu.customize` without an argument opens
 *   the picker alone).
 * - The menu's items in order (submenus indented, separators and headings
 *   as they stand), each with a checkbox (shown / hidden) and Move up /
 *   Move down; drag an item onto another to move it there. Keyboard:
 *   Ctrl+Up / Ctrl+Down on an item's checkbox moves it.
 * - The plug-in slot lists the commands enabled plug-ins place in this
 *   menu (`./pluginSlot.ts`), each with a checkbox (`hide
 *   "plugin.<id>.<cmd>"`); they cannot be moved.
 *
 * The list shows the layout the core announced (`ConfigChanged`), never a
 * local copy; the patches name the whole wish (`./editorModel.ts`).
 */
import { useQueryClient } from "@tanstack/react-query";
import {
  useEffect,
  useId,
  useRef,
  useState,
  type DragEvent,
  type KeyboardEvent,
  type ReactNode,
} from "react";
import { NailError, errorMessageOf } from "../../api/client";
import type { LayoutPatch, LocalizedMessage, MenuItem, MenuItemRef } from "../../api/generated";
import { useLabel, useT } from "../../i18n/I18nProvider";
import { useLayoutConfig } from "../../layout/LayoutContext";
import {
  cachedRevision,
  nextRedo,
  nextUndo,
  refreshEditHistory,
  useEditHistory,
  useEditHistoryStep,
} from "../../state/editHistory";
import { useClient } from "../../state/queries";
import { useUiStoreApi } from "../../state/uiStore";
import { Icon } from "../../widgets/Icon";
import { usePlugins } from "../plugins/queries";
import { menuEditorStoreFor, useMenuEditor } from "./customize";
import {
  customizePatch,
  editorRows,
  isHidden,
  itemOrder,
  moveRef,
  refKey,
  resetPatch,
  toggledHide,
  type EditorRow,
} from "./editorModel";
import { menuTitleId } from "./menuTitles";
import { pluginMenuGroups } from "./pluginSlot";
import { collectHidden } from "./resolve";
import { literalMenuLabel, menuLabelText } from "./sources";

/** The editor's root part. */
export const EDITOR_PART = "menu-editor";

/** What the status line says. */
interface Status {
  tone: "done" | "error";
  message: LocalizedMessage;
  /** Offer "Undo anyway" / "Redo anyway" (the file changed on disk). */
  retry?: "undo" | "redo";
}

/** Sends the editor's patches and steps through the layout history. */
function useMenuWriter() {
  const [state, setState] = useState<{ busy: boolean; status: Status | null }>({
    busy: false,
    status: null,
  });
  const { data: history } = useEditHistory("layout");
  const { mutateAsync: stepHistory } = useEditHistoryStep("layout");
  const queryClient = useQueryClient();
  const client = useClient();

  /** Runs one write; the status line says what it did or why it failed. */
  const guarded = async (work: () => Promise<LocalizedMessage>, retry?: "undo" | "redo") => {
    setState((s) => ({ ...s, busy: true }));
    let status: Status;
    try {
      status = { tone: "done", message: await work() };
    } catch (error) {
      const conflict = error instanceof NailError && error.code === "conflict";
      status = { tone: "error", message: errorMessageOf(error) };
      if (conflict && retry) status.retry = retry;
    }
    setState({ busy: false, status });
    return status.tone === "done";
  };

  const send = (patch: LayoutPatch, done: LocalizedMessage) =>
    guarded(async () => {
      const base = cachedRevision(queryClient, "layout");
      await client.request(
        base === undefined
          ? { type: "UpdateLayout", patches: [patch] }
          : { type: "UpdateLayout", patches: [patch], base_revision: base },
        "Done",
      );
      // Written; its `EditHistoryChanged` may still be on its way.
      await refreshEditHistory(queryClient, client, "layout").catch(() => undefined);
      return done;
    });

  const undoRedo = (direction: "undo" | "redo", force = false) =>
    guarded(async () => {
      await stepHistory({ direction, force });
      return { id: direction === "undo" ? "menus-editor-undone" : "menus-editor-redone" };
    }, direction);

  return { history, busy: state.busy, status: state.status, send, undoRedo };
}

/** A row's display text and icon. */
function useRowText() {
  const label = useLabel();
  const layout = useLayoutConfig();
  return (ref: MenuItemRef, own: string | null, icon: string | null) => {
    const def = Object.hasOwn(layout.actions, ref.action) ? layout.actions[ref.action] : undefined;
    return {
      text: menuLabelText(own ?? def?.label ?? literalMenuLabel(ref.action), label),
      icon: icon ?? def?.icon ?? null,
    };
  };
}

/** Before or after a row, by the pointer's position over it. */
function dropsBefore(event: DragEvent<HTMLElement>): boolean {
  const rect = event.currentTarget.getBoundingClientRect();
  return event.clientY < rect.top + rect.height / 2;
}

/** Where a drop of `from` before / after `onto` puts it in the order. */
export function dropIndex(from: number, onto: number, before: boolean): number {
  const at = before ? onto : onto + 1;
  return from < at ? at - 1 : at;
}

/** The window's content. */
export function MenuEditor() {
  const t = useT();
  const label = useLabel();
  const ui = useUiStoreApi();
  const layout = useLayoutConfig();
  const plugins = usePlugins().data;
  const writer = useMenuWriter();
  const rowText = useRowText();
  const base = useId();
  const chosen = useMenuEditor((s) => s.menu);
  const names = Object.keys(layout.menus).sort((a, b) =>
    menuTitle(a, t).localeCompare(menuTitle(b, t)),
  );
  const menu = chosen !== null && Object.hasOwn(layout.menus, chosen) ? chosen : null;
  const items: readonly MenuItem[] = menu !== null ? (layout.menus[menu] ?? []) : [];
  const rows = editorRows(items);
  const order = itemOrder(rows);
  const hidden = collectHidden(items);
  // Commands the menu holds as items of its own are not slot entries.
  const present = new Set(order.map((ref) => ref.action));
  const groups =
    menu !== null ? pluginMenuGroups(menu, plugins, (action) => !present.has(action)) : [];
  const busy = writer.busy;

  const [dragFrom, setDragFrom] = useState<number | null>(null);
  const [drop, setDrop] = useState<{ index: number; before: boolean } | null>(null);
  const [focusKey, setFocusKey] = useState<string | null>(null);
  const list = useRef<HTMLUListElement>(null);

  // Focus the item a keyboard move moved, once the list shows it moved.
  useEffect(() => {
    if (focusKey === null) return;
    const box = list.current?.querySelector<HTMLInputElement>(
      `input[data-key="${CSS.escape(focusKey)}"]`,
    );
    if (box && document.activeElement !== box) box.focus();
  }, [focusKey, layout, busy]);

  const move = async (from: number, to: number, focus: boolean) => {
    if (menu === null || from === to || to < 0 || to >= order.length) return;
    const ref = order[from];
    if (!ref) return;
    if (focus) setFocusKey(refKey(ref));
    await writer.send(customizePatch(menu, moveRef(order, from, to), hidden), {
      id: "menus-editor-moved",
    });
  };

  const toggle = async (ref: MenuItemRef, shown: boolean) => {
    if (menu === null) return;
    await writer.send(customizePatch(menu, order, toggledHide(hidden, ref, shown)), {
      id: shown ? "menus-editor-shown" : "menus-editor-hidden",
    });
  };

  const reset = async () => {
    if (menu === null) return;
    await writer.send(resetPatch(menu), { id: "menus-editor-reset" });
  };

  const onItemKey = (event: KeyboardEvent<HTMLInputElement>, index: number) => {
    if (!(event.ctrlKey || event.metaKey) || busy) return;
    const step = event.key === "ArrowUp" ? -1 : event.key === "ArrowDown" ? 1 : 0;
    if (step === 0) return;
    event.preventDefault();
    void move(index, index + step, true);
  };

  const checkbox = (
    ref: MenuItemRef,
    isShown: boolean,
    text: string,
    icon: string | null,
    onKey?: (event: KeyboardEvent<HTMLInputElement>) => void,
  ): ReactNode => (
    <label data-part="menu-editor.check">
      <input
        type="checkbox"
        data-part="form.checkbox"
        data-key={refKey(ref)}
        checked={isShown}
        disabled={busy}
        aria-describedby={`${base}-keys`}
        onKeyDown={onKey}
        onChange={(event) => {
          void toggle(ref, event.target.checked);
        }}
      />
      <Icon name={icon} part="menu-editor.row.icon" />
      <span data-part="menu-editor.row.label">{text}</span>
    </label>
  );

  const renderRow = (row: EditorRow, at: number): ReactNode => {
    const depth = String(row.depth);
    switch (row.kind) {
      case "separator":
        return (
          <li
            key={`s${String(at)}`}
            data-part="menu-editor.row"
            data-kind="separator"
            data-depth={depth}
          >
            <span
              data-part="menu-editor.rule"
              role="separator"
              aria-label={t("menus-editor-separator")}
            />
          </li>
        );
      case "header":
      case "submenu":
        return (
          <li
            key={`h${String(at)}`}
            data-part="menu-editor.row"
            data-kind={row.kind}
            data-depth={depth}
          >
            <span data-part="menu-editor.row.heading">
              {row.kind === "submenu"
                ? t("menus-editor-submenu", { label: menuLabelText(row.label, label) })
                : menuLabelText(row.label, label)}
            </span>
          </li>
        );
      case "slot":
        return (
          <li
            key={`p${String(at)}`}
            data-part="menu-editor.row"
            data-kind="slot"
            data-depth={depth}
          >
            <span data-part="menu-editor.row.heading">{t("menus-editor-plugins")}</span>
            {groups.length === 0 ? (
              <p data-part="menu-editor.empty">{t("menus-editor-plugins-none")}</p>
            ) : (
              <ul data-part="menu-editor.plugins" aria-label={t("menus-editor-plugins")}>
                {groups.flatMap((group) =>
                  group.commands.map((command) => {
                    const ref: MenuItemRef = { action: command.action, args: [] };
                    const text = rowText(ref, literalMenuLabel(command.title), command.icon);
                    return (
                      <li
                        key={command.action}
                        data-part="menu-editor.row"
                        data-kind="plugin"
                        data-state={isHidden(hidden, ref.action, []) ? "hidden" : "shown"}
                      >
                        {checkbox(ref, !isHidden(hidden, ref.action, []), text.text, text.icon)}
                        <span data-part="menu-editor.row.badge">{group.name}</span>
                      </li>
                    );
                  }),
                )}
              </ul>
            )}
          </li>
        );
      case "item": {
        const { text, icon } = rowText(row.ref, row.label, row.icon);
        const index = row.index;
        return (
          <li
            key={refKey(row.ref)}
            data-part="menu-editor.row"
            data-kind="item"
            data-depth={depth}
            data-state={row.hidden ? "hidden" : "shown"}
            data-drop={drop?.index === index ? (drop.before ? "before" : "after") : undefined}
            data-dragging={dragFrom === index ? "" : undefined}
            draggable={!busy}
            onDragStart={(event) => {
              event.dataTransfer.effectAllowed = "move";
              event.dataTransfer.setData("text/plain", refKey(row.ref));
              setDragFrom(index);
            }}
            onDragEnd={() => {
              setDragFrom(null);
              setDrop(null);
            }}
            onDragOver={(event) => {
              if (dragFrom === null) return;
              event.preventDefault();
              event.dataTransfer.dropEffect = "move";
              const before = dropsBefore(event);
              if (drop?.index !== index || drop.before !== before) setDrop({ index, before });
            }}
            onDragLeave={() => {
              if (drop?.index === index) setDrop(null);
            }}
            onDrop={(event) => {
              event.preventDefault();
              const from = dragFrom;
              setDragFrom(null);
              setDrop(null);
              if (from !== null) void move(from, dropIndex(from, index, dropsBefore(event)), false);
            }}
          >
            <Icon name="grip-vertical" part="menu-editor.grip" />
            {checkbox(row.ref, !row.hidden, text, icon, (event) => {
              onItemKey(event, index);
            })}
            <span data-part="menu-editor.row.commands">
              <button
                type="button"
                data-part="menu-editor.move"
                data-command="up"
                aria-label={t("menus-editor-move-up", { item: text })}
                title={t("menus-editor-move-up", { item: text })}
                disabled={busy || index === 0}
                onClick={() => void move(index, index - 1, false)}
              >
                <Icon name="chevron-up" part="menu-editor.move.icon" />
              </button>
              <button
                type="button"
                data-part="menu-editor.move"
                data-command="down"
                aria-label={t("menus-editor-move-down", { item: text })}
                title={t("menus-editor-move-down", { item: text })}
                disabled={busy || index >= order.length - 1}
                onClick={() => void move(index, index + 1, false)}
              >
                <Icon name="chevron-down" part="menu-editor.move.icon" />
              </button>
            </span>
          </li>
        );
      }
    }
  };

  const { status } = writer;
  const retry = status?.retry;
  const undo = nextUndo(writer.history);
  const redo = nextRedo(writer.history);

  return (
    <div data-part={EDITOR_PART} data-menu={menu ?? undefined} aria-busy={busy}>
      <div data-part="menu-editor.header">
        <div data-part="form.field" data-field="menu">
          <label data-part="form.label" htmlFor={`${base}-menu`}>
            {t("menus-editor-choose")}
          </label>
          <select
            id={`${base}-menu`}
            data-part="form.select"
            data-width="medium"
            value={menu ?? ""}
            onChange={(event) => {
              menuEditorStoreFor(ui)
                .getState()
                .choose(event.target.value === "" ? null : event.target.value);
            }}
          >
            {menu === null && <option value="">{t("menus-editor-choose-placeholder")}</option>}
            {names.map((name) => (
              <option key={name} value={name}>
                {menuTitle(name, t)}
              </option>
            ))}
          </select>
        </div>
        <p id={`${base}-keys`} data-part="menu-editor.intro">
          {t("menus-editor-intro")}
        </p>
      </div>

      {menu === null ? (
        <p data-part="menu-editor.empty">{t("menus-editor-pick")}</p>
      ) : (
        <ul ref={list} data-part="menu-editor.list" aria-label={menuTitle(menu, t)}>
          {rows.map(renderRow)}
        </ul>
      )}

      <p data-part="menu-editor.status" data-tone={status?.tone} role="status">
        {status && t(status.message.id, status.message.args)}
        {retry !== undefined && (
          <button
            type="button"
            data-part="form.button"
            data-command="force"
            disabled={busy}
            onClick={() => void writer.undoRedo(retry, true)}
          >
            {t(`menus-editor-${retry}-anyway`)}
          </button>
        )}
      </p>

      <div data-part="menu-editor.commands">
        <button
          type="button"
          data-part="form.button"
          data-command="undo"
          disabled={busy || undo === null}
          onClick={() => void writer.undoRedo("undo")}
        >
          <Icon name="undo-2" part="form.button.icon" />
          {t("common-undo")}
        </button>
        <button
          type="button"
          data-part="form.button"
          data-command="redo"
          disabled={busy || redo === null}
          onClick={() => void writer.undoRedo("redo")}
        >
          <Icon name="redo-2" part="form.button.icon" />
          {t("common-redo")}
        </button>
        <button
          type="button"
          data-part="form.button"
          data-command="reset"
          disabled={busy || menu === null}
          onClick={() => void reset()}
        >
          <Icon name="rotate-ccw" part="form.button.icon" />
          {t("common-reset-to-default")}
        </button>
      </div>
    </div>
  );
}

/** A menu's title in the picker (its name when Nail has no text for it). */
function menuTitle(name: string, t: (id: string) => string): string {
  const id = menuTitleId(name);
  return id === null ? name : t(id);
}
