/**
 * The in-app editors' undo histories (M5d, ADR 0131: `GetEditHistory`,
 * `UndoEdit`, `RedoEdit`, pushed as `EditHistoryChanged`). One history per
 * scope: `layout` (`layout.kdl`; the layout editor and the toolbar
 * customizer) and `appearance` (`theme.kdl` and the user themes; Appearance
 * and the theme editor). Every write the core makes to those files is an
 * entry, also the M1b editors' divider / toolbar / key edits and
 * `SetTheme` / `SetThemePreferences`.
 *
 * `history.revision` is the scope's main file's revision now: pass it as
 * `base_revision` of `UpdateLayout` / `EditTheme`, so an edit made on a
 * layout that changed on disk answers `conflict` (`edit-issue-conflict`)
 * instead of changing the wrong node. Undo / redo answer `conflict` too when
 * a file changed on disk; offer "Undo anyway" (`force`).
 */
import { useMutation, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";
import { NailError, type NailClient } from "../api/client";
import type { EditHistory, HistoryScope, LayoutPatch } from "../api/generated";
import { useClient } from "./queries";

/** The query key of a scope's history. */
export const editHistoryKey = (scope: HistoryScope) => ["edit-history", scope] as const;

/** A history without entries (before the first answer, or an old core). */
export function emptyHistory(scope: HistoryScope): EditHistory {
  return { scope, revision: "none", undo: [], redo: [] };
}

/** Asks the core for the scope's history. */
async function fetchEditHistory(client: NailClient, scope: HistoryScope): Promise<EditHistory> {
  const response = await client.call({ type: "GetEditHistory", scope });
  // A core without the request: nothing to undo.
  return response.type === "EditHistory" ? response.history : emptyHistory(scope);
}

/** The scope's undo history; `EditHistoryChanged` keeps it current. */
export function useEditHistory(scope: HistoryScope) {
  const client = useClient();
  return useQuery({
    queryKey: editHistoryKey(scope),
    queryFn: () => fetchEditHistory(client, scope),
    staleTime: Number.POSITIVE_INFINITY,
    retry: false,
  });
}

/** Puts a history (event or answer) into the cache. */
export function applyEditHistory(queryClient: QueryClient, history: EditHistory): void {
  queryClient.setQueryData(editHistoryKey(history.scope), history);
}

/** The scope's revision as the cache knows it (`undefined` before the first answer). */
export function cachedRevision(queryClient: QueryClient, scope: HistoryScope): string | undefined {
  return queryClient.getQueryData<EditHistory>(editHistoryKey(scope))?.revision;
}

/**
 * Reads the scope's history into the cache after a write whose answer
 * carries none (`UpdateLayout` answers `Done`). Its `EditHistoryChanged`
 * may arrive after the answer, and an edit sent before it would name the
 * revision the write replaced and answer `conflict` (R8).
 */
export async function refreshEditHistory(
  queryClient: QueryClient,
  client: NailClient,
  scope: HistoryScope,
): Promise<void> {
  applyEditHistory(queryClient, await fetchEditHistory(client, scope));
}

/** Whether a write or an undo step failed because the file changed on disk ("Undo anyway"). */
export function isEditConflict(error: unknown): boolean {
  return error instanceof NailError && error.code === "conflict";
}

/**
 * The in-app layout editors' write (the layout editor, the toolbar
 * customizer, the menu editor): `UpdateLayout` with the layout history's
 * revision as `base_revision`, then the history refreshed (its
 * `EditHistoryChanged` may still be on its way). Throws what the core
 * answered (`conflict`: {@link isEditConflict}).
 */
export async function writeLayoutEdit(
  client: NailClient,
  queryClient: QueryClient,
  patches: LayoutPatch[],
): Promise<void> {
  const base = cachedRevision(queryClient, "layout");
  await client.request(
    base === undefined
      ? { type: "UpdateLayout", patches }
      : { type: "UpdateLayout", patches, base_revision: base },
    "Done",
  );
  await refreshEditHistory(queryClient, client, "layout").catch(() => undefined);
}

/** The next entry Undo / Redo would take, `null` when there is none. */
/**
 * The history direction of a key press: Ctrl+Z undo, Ctrl+Y / Ctrl+Shift+Z
 * redo (`null` for anything else). The editors' keyboard way back (M5d
 * review, ADR 0138).
 */
export function historyKey(
  event: Pick<KeyboardEvent, "key" | "ctrlKey" | "metaKey" | "shiftKey" | "altKey">,
): "undo" | "redo" | null {
  if (!(event.ctrlKey || event.metaKey) || event.altKey) return null;
  const key = event.key.toLowerCase();
  if (key === "z") return event.shiftKey ? "redo" : "undo";
  if (key === "y" && !event.shiftKey) return "redo";
  return null;
}

/**
 * Whether the element keeps its own text undo (Ctrl+Z stays the field's).
 * A field marked `data-history-keys` (an editor's value field holding its
 * saved value, nothing typed) leaves Ctrl+Z to the history.
 */
export function isTextField(target: EventTarget | null): boolean {
  if (target instanceof HTMLElement && target.hasAttribute("data-history-keys")) return false;
  if (target instanceof HTMLTextAreaElement) return true;
  if (target instanceof HTMLElement && target.isContentEditable) return true;
  return (
    target instanceof HTMLInputElement &&
    ["text", "search", "url", "email", "number", "password", "tel"].includes(target.type)
  );
}

export function nextUndo(history: EditHistory | undefined) {
  return history?.undo.at(-1) ?? null;
}

/** See {@link nextUndo}. */
export function nextRedo(history: EditHistory | undefined) {
  return history?.redo.at(-1) ?? null;
}

/**
 * Undo (`direction: "undo"`) or redo the scope's last entry; `force` undoes
 * over changes made on disk. Rejects with the core's error (`conflict`,
 * `invalid_request` for nothing to undo).
 */
export function useEditHistoryStep(scope: HistoryScope) {
  const client = useClient();
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async ({ direction, force }: { direction: "undo" | "redo"; force?: boolean }) =>
      (
        await client.request(
          direction === "undo"
            ? { type: "UndoEdit", scope, force: force ?? false }
            : { type: "RedoEdit", scope, force: force ?? false },
          "EditHistory",
        )
      ).history,
    onSuccess: (history) => {
      applyEditHistory(queryClient, history);
    },
  });
}
