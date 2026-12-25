export type ClipboardKind = 'text' | 'image' | 'files' | 'other';
export type HistoryScope = 'all' | 'favorites';

export interface ClipboardColorDto {
  red: number;
  green: number;
  blue: number;
  alpha: number;
  hex: string;
}

export interface ClipboardRecordDto {
  id: string;
  createdAtMs: number;
  kind: ClipboardKind;
  title: string;
  subtitle: string;
  previewText: string | null;
  cardPreviewText: string | null;
  isPreviewTruncated: boolean;
  isFavorite: boolean;
  canPastePlainText: boolean;
  quickPasteNumber: number | null;
  detectedUrl: string | null;
  detectedColor: ClipboardColorDto | null;
  isCodeLike: boolean;
  fileNames: string[];
  hasImage: boolean;
  imageWidth: number | null;
  imageHeight: number | null;
  hasRtf: boolean;
  hasHtml: boolean;
  sourceAppName: string | null;
  totalPayloadBytes: number;
}

export interface HistoryStateDto {
  records: ClipboardRecordDto[];
  totalCount: number;
  favoriteCount: number;
  ordinaryCount: number;
  selectedRecordId: string | null;
  historyScope: HistoryScope;
  kindFilter: ClipboardKind | null;
  searchText: string;
  isCapturePaused: boolean;
  pasteToActiveApplication: boolean;
  actionErrorMessage: string | null;
}

export interface HotKeyDto {
  key: string;
  keyCode: number;
  modifiers: number;
  displayName: string;
  isDefault: boolean;
}

export interface ExcludedApplicationDto {
  identifier: string;
  name: string;
}

export interface SettingsDto {
  launchAtLogin: boolean;
  pasteToActiveApplication: boolean;
  hotKey: HotKeyDto;
  hotKeyErrorMessage: string | null;
  maximumRecordCount: number;
  maximumAgeDays: number;
  isCapturePaused: boolean;
  excludedApplications: ExcludedApplicationDto[];
  totalCount: number;
  favoriteCount: number;
  ordinaryCount: number;
  appVersion: string;
}

export interface RunningApplicationDto {
  identifier: string;
  name: string;
  executablePath: string | null;
}

export interface SelectRecordResultDto {
  success: boolean;
  pastedDirectly: boolean;
  errorMessage: string | null;
}

export const TAURI_EVENTS = {
  HISTORY_UPDATED: 'mepaste://history-updated',
  SETTINGS_UPDATED: 'mepaste://settings-updated',
  PANEL_SHOWN: 'mepaste://panel-shown',
  PANEL_HIDDEN: 'mepaste://panel-hidden',
} as const;
