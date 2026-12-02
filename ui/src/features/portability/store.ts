/**
 * UI state of this feature, one store per UI store: which finished job the
 * report dialog shows, whether the system file dialog is unavailable (web
 * mode: paths are typed), what the diagnostics dialog should include
 * when it was opened for particular messages, and the contacts the export
 * wizard was opened for.
 */
import { useStore } from "zustand";
import { createStore, type StoreApi } from "zustand/vanilla";
import type { ContactId, JobId, MessageId } from "../../api/generated";
import { useUiStoreApi, type UiStore, UiStoreMap } from "../../state/uiStore";

export interface PortabilityUiState {
  /** The job the report dialog shows. */
  reportJobId: JobId | null;
  /** `PickPath` answered `unsupported`: no Browse buttons, typed paths only. */
  pickerUnavailable: boolean;
  /** Messages the diagnostics dialog offers to include (opt-in). */
  diagnosticsMessages: MessageId[];
  /** Contacts the export wizard exports (R10: a contact's "Export vCard…"); empty = none. */
  exportContacts: ContactId[];
  showReport: (jobId: JobId) => void;
  setPickerUnavailable: () => void;
  setDiagnosticsMessages: (ids: MessageId[]) => void;
  setExportContacts: (ids: ContactId[]) => void;
}

const stores = new UiStoreMap<StoreApi<PortabilityUiState>>();

export function createPortabilityStore(): StoreApi<PortabilityUiState> {
  return createStore<PortabilityUiState>()((set) => ({
    reportJobId: null,
    pickerUnavailable: false,
    diagnosticsMessages: [],
    exportContacts: [],
    showReport: (reportJobId) => {
      set({ reportJobId });
    },
    setPickerUnavailable: () => {
      set({ pickerUnavailable: true });
    },
    setDiagnosticsMessages: (diagnosticsMessages) => {
      set({ diagnosticsMessages });
    },
    setExportContacts: (exportContacts) => {
      set({ exportContacts });
    },
  }));
}

/** The portability store of a UI store. */
export function portabilityStoreFor(ui: UiStore): StoreApi<PortabilityUiState> {
  return stores.obtain(ui, () => createPortabilityStore());
}

export function usePortabilityState<T>(selector: (state: PortabilityUiState) => T): T {
  return useStore(portabilityStoreFor(useUiStoreApi()), selector);
}
