import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import {
  TAURI_EVENTS,
  type ClipboardKind,
  type ClipboardRecordDto,
  type HistoryScope,
  type HistoryStateDto,
  type RunningApplicationDto,
  type SelectRecordResultDto,
  type SettingsDto,
} from '../types';
import { DEFAULT_HOTKEY, formatHotKeyDisplay, isDefaultHotKey } from '../utils/hotKey';

export interface MePasteApi {
  readonly isTauri: boolean;
  getWindowLabel(): Promise<'history' | 'settings'>;

  // History commands
  getHistoryState(): Promise<HistoryStateDto>;
  getRecordThumbnail(id: string): Promise<string | null>;
  setSearchText(text: string): Promise<HistoryStateDto>;
  setHistoryScope(scope: HistoryScope): Promise<HistoryStateDto>;
  setKindFilter(kind: ClipboardKind | null): Promise<HistoryStateDto>;
  setSelectedRecord(id: string | null): Promise<HistoryStateDto>;
  moveSelection(offset: number): Promise<HistoryStateDto>;
  selectRecord(
    id: string,
    asPlainText: boolean,
    copyOnly: boolean
  ): Promise<SelectRecordResultDto>;
  selectCurrentRecord(asPlainText: boolean): Promise<SelectRecordResultDto>;
  quickPaste(number: number, asPlainText: boolean): Promise<SelectRecordResultDto>;
  toggleFavorite(id: string): Promise<HistoryStateDto>;
  deleteRecord(id: string): Promise<HistoryStateDto>;
  clearHistory(includeFavorites: boolean): Promise<HistoryStateDto>;
  hideHistoryPanel(): Promise<void>;
  openSettingsWindow(): Promise<void>;

  // Settings commands
  getSettings(): Promise<SettingsDto>;
  setLaunchAtLogin(enabled: boolean): Promise<SettingsDto>;
  setPasteToActiveApplication(enabled: boolean): Promise<SettingsDto>;
  updateHotKey(keyCode: number, modifiers: number, key?: string): Promise<SettingsDto>;
  resetHotKey(): Promise<SettingsDto>;
  setRetentionPolicy(maximumRecordCount: number, maximumAgeDays: number): Promise<SettingsDto>;
  setCapturePaused(paused: boolean): Promise<SettingsDto>;
  addExcludedApplication(identifier: string, name: string): Promise<SettingsDto>;
  removeExcludedApplication(identifier: string): Promise<SettingsDto>;
  listRunningApplications(): Promise<RunningApplicationDto[]>;

  // Event subscriptions
  onHistoryUpdated(handler: (state: HistoryStateDto) => void): Promise<UnlistenFn>;
  onSettingsUpdated(handler: (settings: SettingsDto) => void): Promise<UnlistenFn>;
  onPanelShown(handler: (state: HistoryStateDto) => void): Promise<UnlistenFn>;
  onPanelHidden(handler: () => void): Promise<UnlistenFn>;
}

export function isTauriEnvironment(): boolean {
  return (
    typeof window !== 'undefined' &&
    '__TAURI_INTERNALS__' in window &&
    Boolean((window as unknown as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__)
  );
}

export function resolveRouteFromLocation(): 'history' | 'settings' | null {
  if (typeof window === 'undefined') return null;
  const hash = window.location.hash.replace(/^#\/?/, '').toLowerCase();
  if (hash === 'settings') return 'settings';
  if (hash === 'history') return 'history';
  const params = new URLSearchParams(window.location.search);
  const view = params.get('view')?.toLowerCase();
  if (view === 'settings') return 'settings';
  if (view === 'history') return 'history';
  return null;
}

class TauriMePasteApi implements MePasteApi {
  readonly isTauri = true;

  async getWindowLabel(): Promise<'history' | 'settings'> {
    const fromLocation = resolveRouteFromLocation();
    if (fromLocation) return fromLocation;
    try {
      const label = getCurrentWindow().label.toLowerCase();
      return label === 'settings' ? 'settings' : 'history';
    } catch {
      return 'history';
    }
  }

  getHistoryState(): Promise<HistoryStateDto> {
    return invoke<HistoryStateDto>('get_history_state');
  }

  getRecordThumbnail(id: string): Promise<string | null> {
    return invoke<string | null>('get_record_thumbnail', { id });
  }

  setSearchText(text: string): Promise<HistoryStateDto> {
    return invoke<HistoryStateDto>('set_search_text', { text });
  }

  setHistoryScope(scope: HistoryScope): Promise<HistoryStateDto> {
    return invoke<HistoryStateDto>('set_history_scope', { scope });
  }

  setKindFilter(kind: ClipboardKind | null): Promise<HistoryStateDto> {
    return invoke<HistoryStateDto>('set_kind_filter', { kind });
  }

  setSelectedRecord(id: string | null): Promise<HistoryStateDto> {
    return invoke<HistoryStateDto>('set_selected_record', { id });
  }

  moveSelection(offset: number): Promise<HistoryStateDto> {
    return invoke<HistoryStateDto>('move_selection', { offset });
  }

  selectRecord(
    id: string,
    asPlainText: boolean,
    copyOnly: boolean
  ): Promise<SelectRecordResultDto> {
    return invoke<SelectRecordResultDto>('select_record', {
      id,
      asPlainText,
      copyOnly,
    });
  }

  selectCurrentRecord(asPlainText: boolean): Promise<SelectRecordResultDto> {
    return invoke<SelectRecordResultDto>('select_current_record', { asPlainText });
  }

  quickPaste(number: number, asPlainText: boolean): Promise<SelectRecordResultDto> {
    return invoke<SelectRecordResultDto>('quick_paste', { number, asPlainText });
  }

  toggleFavorite(id: string): Promise<HistoryStateDto> {
    return invoke<HistoryStateDto>('toggle_favorite', { id });
  }

  deleteRecord(id: string): Promise<HistoryStateDto> {
    return invoke<HistoryStateDto>('delete_record', { id });
  }

  clearHistory(includeFavorites: boolean): Promise<HistoryStateDto> {
    return invoke<HistoryStateDto>('clear_history', { includeFavorites });
  }

  hideHistoryPanel(): Promise<void> {
    return invoke<void>('hide_history_panel');
  }

  openSettingsWindow(): Promise<void> {
    return invoke<void>('open_settings_window');
  }

  getSettings(): Promise<SettingsDto> {
    return invoke<SettingsDto>('get_settings');
  }

  setLaunchAtLogin(enabled: boolean): Promise<SettingsDto> {
    return invoke<SettingsDto>('set_launch_at_login', { enabled });
  }

  setPasteToActiveApplication(enabled: boolean): Promise<SettingsDto> {
    return invoke<SettingsDto>('set_paste_to_active_application', { enabled });
  }

  updateHotKey(keyCode: number, modifiers: number, key?: string): Promise<SettingsDto> {
    return invoke<SettingsDto>('update_hot_key', {
      keyCode,
      modifiers,
      key: key ?? null,
    });
  }

  resetHotKey(): Promise<SettingsDto> {
    return invoke<SettingsDto>('reset_hot_key');
  }

  setRetentionPolicy(maximumRecordCount: number, maximumAgeDays: number): Promise<SettingsDto> {
    return invoke<SettingsDto>('set_retention_policy', {
      maximumRecordCount,
      maximumAgeDays,
    });
  }

  setCapturePaused(paused: boolean): Promise<SettingsDto> {
    return invoke<SettingsDto>('set_capture_paused', { paused });
  }

  addExcludedApplication(identifier: string, name: string): Promise<SettingsDto> {
    return invoke<SettingsDto>('add_excluded_application', { identifier, name });
  }

  removeExcludedApplication(identifier: string): Promise<SettingsDto> {
    return invoke<SettingsDto>('remove_excluded_application', { identifier });
  }

  listRunningApplications(): Promise<RunningApplicationDto[]> {
    return invoke<RunningApplicationDto[]>('list_running_applications');
  }

  onHistoryUpdated(handler: (state: HistoryStateDto) => void): Promise<UnlistenFn> {
    return listen<HistoryStateDto>(TAURI_EVENTS.HISTORY_UPDATED, (e) => handler(e.payload));
  }

  onSettingsUpdated(handler: (settings: SettingsDto) => void): Promise<UnlistenFn> {
    return listen<SettingsDto>(TAURI_EVENTS.SETTINGS_UPDATED, (e) => handler(e.payload));
  }

  onPanelShown(handler: (state: HistoryStateDto) => void): Promise<UnlistenFn> {
    return listen<HistoryStateDto>(TAURI_EVENTS.PANEL_SHOWN, (e) => handler(e.payload));
  }

  onPanelHidden(handler: () => void): Promise<UnlistenFn> {
    return listen<null>(TAURI_EVENTS.PANEL_HIDDEN, () => handler());
  }
}

/* ==================== Browser Mock Fallback ==================== */

const SAMPLE_IMAGE_DATA_URL =
  'data:image/svg+xml;utf8,' +
  encodeURIComponent(
    `<svg xmlns="http://www.w3.org/2000/svg" width="320" height="200" viewBox="0 0 320 200">
      <defs>
        <linearGradient id="g" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0%" stop-color="#4580FA"/>
          <stop offset="55%" stop-color="#735CF5"/>
          <stop offset="100%" stop-color="#AD5CED"/>
        </linearGradient>
      </defs>
      <rect width="320" height="200" rx="16" fill="url(#g)"/>
      <circle cx="96" cy="76" r="24" fill="rgba(255,255,255,0.28)"/>
      <path d="M40 165 L125 96 L185 142 L230 108 L285 165 Z" fill="rgba(255,255,255,0.85)"/>
      <text x="160" y="34" text-anchor="middle" fill="#ffffff" font-family="Segoe UI, sans-serif" font-size="14" font-weight="600">MePaste Preview Screenshot</text>
    </svg>`
  );

function buildDefaultMockRecords(): ClipboardRecordDto[] {
  const now = Date.now();
  return [
    {
      id: 'rec-text-1',
      createdAtMs: now - 15_000,
      kind: 'text',
      title: 'MePaste Windows 剪贴板历史工具',
      subtitle: '68 个字符',
      previewText:
        'MePaste Windows 版已就绪：按 Ctrl+Shift+V 随时呼出底部历史面板，支持纯文本粘贴、永久收藏与隐私应用排除。',
      cardPreviewText:
        'MePaste Windows 版已就绪：按 Ctrl+Shift+V 随时呼出底部历史面板，支持纯文本粘贴、永久收藏与隐私应用排除。',
      isPreviewTruncated: false,
      isFavorite: true,
      canPastePlainText: true,
      quickPasteNumber: 1,
      detectedUrl: null,
      detectedColor: null,
      isCodeLike: false,
      fileNames: [],
      hasImage: false,
      imageWidth: null,
      imageHeight: null,
      hasRtf: false,
      hasHtml: false,
      sourceAppName: 'Notepad',
      totalPayloadBytes: 184,
    },
    {
      id: 'rec-code-2',
      createdAtMs: now - 3 * 60_000,
      kind: 'text',
      title: 'const result = await invoke("select_record", { id });',
      subtitle: '142 个字符',
      previewText:
        'export async function pasteRecord(id: string) {\n  const result = await invoke("select_record", { id, asPlainText: false });\n  return result;\n}',
      cardPreviewText:
        'export async function pasteRecord(id: string) {\n  const result = await invoke("select_record", { id, asPlainText: false });\n  return result;\n}',
      isPreviewTruncated: false,
      isFavorite: false,
      canPastePlainText: true,
      quickPasteNumber: 2,
      detectedUrl: null,
      detectedColor: null,
      isCodeLike: true,
      fileNames: [],
      hasImage: false,
      imageWidth: null,
      imageHeight: null,
      hasRtf: false,
      hasHtml: false,
      sourceAppName: 'VS Code',
      totalPayloadBytes: 142,
    },
    {
      id: 'rec-link-3',
      createdAtMs: now - 14 * 60_000,
      kind: 'text',
      title: 'https://github.com/wojustme/MePaste/releases',
      subtitle: '44 个字符',
      previewText: 'https://github.com/wojustme/MePaste/releases',
      cardPreviewText: 'https://github.com/wojustme/MePaste/releases',
      isPreviewTruncated: false,
      isFavorite: true,
      canPastePlainText: true,
      quickPasteNumber: 3,
      detectedUrl: 'https://github.com/wojustme/MePaste/releases',
      detectedColor: null,
      isCodeLike: false,
      fileNames: [],
      hasImage: false,
      imageWidth: null,
      imageHeight: null,
      hasRtf: false,
      hasHtml: false,
      sourceAppName: 'Edge',
      totalPayloadBytes: 44,
    },
    {
      id: 'rec-color-4',
      createdAtMs: now - 42 * 60_000,
      kind: 'text',
      title: '#4580FA',
      subtitle: '7 个字符',
      previewText: '#4580FA',
      cardPreviewText: '#4580FA',
      isPreviewTruncated: false,
      isFavorite: false,
      canPastePlainText: true,
      quickPasteNumber: 4,
      detectedUrl: null,
      detectedColor: {
        red: 0x45 / 255,
        green: 0x80 / 255,
        blue: 0xfa / 255,
        alpha: 1,
        hex: '#4580FA',
      },
      isCodeLike: false,
      fileNames: [],
      hasImage: false,
      imageWidth: null,
      imageHeight: null,
      hasRtf: false,
      hasHtml: false,
      sourceAppName: 'Figma',
      totalPayloadBytes: 7,
    },
    {
      id: 'rec-image-5',
      createdAtMs: now - 2 * 3600_000,
      kind: 'image',
      title: '图片',
      subtitle: '1440 × 900',
      previewText: null,
      cardPreviewText: null,
      isPreviewTruncated: false,
      isFavorite: false,
      canPastePlainText: false,
      quickPasteNumber: 5,
      detectedUrl: null,
      detectedColor: null,
      isCodeLike: false,
      fileNames: [],
      hasImage: true,
      imageWidth: 1440,
      imageHeight: 900,
      hasRtf: false,
      hasHtml: false,
      sourceAppName: 'SnippingTool',
      totalPayloadBytes: 428_120,
    },
    {
      id: 'rec-files-6',
      createdAtMs: now - 5 * 3600_000,
      kind: 'files',
      title: 'MePaste-v0.0.8-win-x64.exe, release-notes.md, design-spec.pdf, icons.zip',
      subtitle: '4 个文件',
      previewText: null,
      cardPreviewText: null,
      isPreviewTruncated: false,
      isFavorite: false,
      canPastePlainText: false,
      quickPasteNumber: 6,
      detectedUrl: null,
      detectedColor: null,
      isCodeLike: false,
      fileNames: [
        'MePaste-v0.0.8-win-x64.exe',
        'release-notes.md',
        'design-spec.pdf',
        'icons.zip',
      ],
      hasImage: false,
      imageWidth: null,
      imageHeight: null,
      hasRtf: false,
      hasHtml: false,
      sourceAppName: 'Explorer',
      totalPayloadBytes: 256,
    },
    {
      id: 'rec-rtf-7',
      createdAtMs: now - 26 * 3600_000,
      kind: 'text',
      title: '季度发布说明（富文本摘要）',
      subtitle: '2480 个字符',
      previewText:
        '季度发布说明（富文本摘要）：本版本新增 Windows 原生便携版、全局快捷键录制、应用排除与灵敏的直接粘贴降级机制。使用 Shift+Enter 可直接去除富文本样式以纯文本粘贴…',
      cardPreviewText:
        '季度发布说明（富文本摘要）：本版本新增 Windows 原生便携版、全局快捷键录制、应用排除与灵敏的直接粘贴降级机制。使用 Shift+Enter 可直接去除富文本样式以纯文本粘贴…',
      isPreviewTruncated: true,
      isFavorite: false,
      canPastePlainText: true,
      quickPasteNumber: 7,
      detectedUrl: null,
      detectedColor: null,
      isCodeLike: false,
      fileNames: [],
      hasImage: false,
      imageWidth: null,
      imageHeight: null,
      hasRtf: true,
      hasHtml: true,
      sourceAppName: 'Word',
      totalPayloadBytes: 9_620,
    },
  ];
}

const DEFAULT_RUNNING_APPS: RunningApplicationDto[] = [
  { identifier: '1password.exe', name: '1Password', executablePath: 'C:\\Program Files\\1Password\\1Password.exe' },
  { identifier: 'keepassxc.exe', name: 'KeePassXC', executablePath: 'C:\\Program Files\\KeePassXC\\KeePassXC.exe' },
  { identifier: 'msedge.exe', name: 'Microsoft Edge', executablePath: 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe' },
  { identifier: 'chrome.exe', name: 'Google Chrome', executablePath: 'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe' },
  { identifier: 'code.exe', name: 'Visual Studio Code', executablePath: 'C:\\Users\\Me\\AppData\\Local\\Programs\\Microsoft VS Code\\Code.exe' },
  { identifier: 'windowsterminal.exe', name: 'Windows Terminal', executablePath: 'C:\\Program Files\\WindowsApps\\WindowsTerminal.exe' },
];

export interface MockApiOptions {
  initialRecords?: ClipboardRecordDto[];
  initialSettings?: Partial<SettingsDto>;
  runningApps?: RunningApplicationDto[];
  windowLabel?: 'history' | 'settings';
}

export interface MockMePasteApi extends MePasteApi {
  emitPanelHidden(): void;
  emitPanelShown(): void;
  emitHistoryUpdated(): void;
  getLastSelectCall(): { id: string; asPlainText: boolean; copyOnly: boolean } | null;
  getSelectCallHistory(): Array<{ id: string; asPlainText: boolean; copyOnly: boolean }>;
  wasHideCalled(): boolean;
  wasOpenSettingsCalled(): boolean;
}

export function createMockMePasteApi(options: MockApiOptions = {}): MockMePasteApi {
  let allRecords: ClipboardRecordDto[] = (options.initialRecords ?? buildDefaultMockRecords()).map(
    (r) => ({ ...r })
  );
  let historyScope: HistoryScope = 'all';
  let kindFilter: ClipboardKind | null = null;
  let searchText = '';
  let selectedRecordId: string | null = allRecords[0]?.id ?? null;
  let actionErrorMessage: string | null = null;

  let settings: SettingsDto = {
    launchAtLogin: false,
    pasteToActiveApplication: true,
    hotKey: { ...DEFAULT_HOTKEY },
    hotKeyErrorMessage: null,
    maximumRecordCount: 500,
    maximumAgeDays: 30,
    isCapturePaused: false,
    excludedApplications: [{ identifier: '1password.exe', name: '1Password' }],
    totalCount: allRecords.length,
    favoriteCount: allRecords.filter((r) => r.isFavorite).length,
    ordinaryCount: allRecords.filter((r) => !r.isFavorite).length,
    appVersion: 'dev-preview',
    ...options.initialSettings,
  };

  const runningApps = options.runningApps ?? DEFAULT_RUNNING_APPS;
  const historyListeners = new Set<(state: HistoryStateDto) => void>();
  const settingsListeners = new Set<(s: SettingsDto) => void>();
  const shownListeners = new Set<(state: HistoryStateDto) => void>();
  const hiddenListeners = new Set<() => void>();

  let lastSelectCall: { id: string; asPlainText: boolean; copyOnly: boolean } | null = null;
  const selectCallHistory: Array<{ id: string; asPlainText: boolean; copyOnly: boolean }> = [];
  let hideCalled = false;
  let openSettingsCalled = false;

  const computeFiltered = (): ClipboardRecordDto[] => {
    let list = historyScope === 'favorites' ? allRecords.filter((r) => r.isFavorite) : [...allRecords];
    if (kindFilter) {
      list = list.filter((r) => r.kind === kindFilter);
    }
    const trimmed = searchText.trim().toLowerCase();
    if (trimmed) {
      const tokens = trimmed.split(/\s+/).filter(Boolean);
      list = list.filter((r) => {
        const hay = [
          r.title,
          r.subtitle,
          r.previewText ?? '',
          r.cardPreviewText ?? '',
          r.fileNames.join(' '),
          r.sourceAppName ?? '',
          r.kind,
        ]
          .join(' ')
          .toLowerCase();
        return tokens.every((t) => hay.includes(t));
      });
    }
    return list.map((r, idx) => ({
      ...r,
      quickPasteNumber: idx < 9 ? idx + 1 : null,
    }));
  };

  const syncSelection = (filtered: ClipboardRecordDto[]) => {
    if (selectedRecordId && filtered.some((r) => r.id === selectedRecordId)) {
      return;
    }
    selectedRecordId = filtered[0]?.id ?? null;
  };

  const buildHistoryState = (): HistoryStateDto => {
    const filtered = computeFiltered();
    syncSelection(filtered);
    const favoriteCount = allRecords.filter((r) => r.isFavorite).length;
    return {
      records: filtered,
      totalCount: allRecords.length,
      favoriteCount,
      ordinaryCount: allRecords.length - favoriteCount,
      selectedRecordId,
      historyScope,
      kindFilter,
      searchText,
      isCapturePaused: settings.isCapturePaused,
      pasteToActiveApplication: settings.pasteToActiveApplication,
      actionErrorMessage,
    };
  };

  const buildSettings = (): SettingsDto => {
    const favoriteCount = allRecords.filter((r) => r.isFavorite).length;
    settings = {
      ...settings,
      totalCount: allRecords.length,
      favoriteCount,
      ordinaryCount: allRecords.length - favoriteCount,
    };
    return {
      ...settings,
      hotKey: { ...settings.hotKey },
      excludedApplications: settings.excludedApplications.map((a) => ({ ...a })),
    };
  };

  const notifyHistory = () => {
    const snap = buildHistoryState();
    historyListeners.forEach((fn) => fn(snap));
    return snap;
  };

  const notifySettings = () => {
    const snap = buildSettings();
    settingsListeners.forEach((fn) => fn(snap));
    return snap;
  };

  const enforceRetention = () => {
    const now = Date.now();
    const cutoff =
      settings.maximumAgeDays > 0 ? now - settings.maximumAgeDays * 86_400_000 : null;
    let ordinary = 0;
    allRecords = allRecords.filter((r) => {
      if (r.isFavorite) return true;
      if (cutoff !== null && r.createdAtMs < cutoff) return false;
      if (settings.maximumRecordCount > 0 && ordinary >= settings.maximumRecordCount) return false;
      ordinary += 1;
      return true;
    });
  };

  const performSelect = (
    record: ClipboardRecordDto | undefined,
    asPlainText: boolean,
    copyOnly: boolean
  ): SelectRecordResultDto => {
    actionErrorMessage = null;
    if (!record) {
      return { success: false, pastedDirectly: false, errorMessage: '记录不存在。' };
    }
    if (asPlainText && !record.canPastePlainText) {
      actionErrorMessage = '无法将此内容转换为纯文本，剪贴板未更改。';
      notifyHistory();
      return { success: false, pastedDirectly: false, errorMessage: actionErrorMessage };
    }

    lastSelectCall = { id: record.id, asPlainText, copyOnly };
    selectCallHistory.push(lastSelectCall);
    // Promote record to top
    const idx = allRecords.findIndex((r) => r.id === record.id);
    if (idx >= 0) {
      const promoted = { ...allRecords[idx], createdAtMs: Date.now() };
      allRecords.splice(idx, 1);
      allRecords.unshift(promoted);
      selectedRecordId = promoted.id;
    }
    notifyHistory();
    return {
      success: true,
      pastedDirectly: !copyOnly && settings.pasteToActiveApplication,
      errorMessage: null,
    };
  };

  return {
    isTauri: false,

    async getWindowLabel() {
      if (options.windowLabel) return options.windowLabel;
      return resolveRouteFromLocation() ?? 'history';
    },

    async getHistoryState() {
      return buildHistoryState();
    },

    async getRecordThumbnail(id: string) {
      const rec = allRecords.find((r) => r.id === id);
      return rec?.hasImage ? SAMPLE_IMAGE_DATA_URL : null;
    },

    async setSearchText(text: string) {
      searchText = text;
      actionErrorMessage = null;
      return notifyHistory();
    },

    async setHistoryScope(scope: HistoryScope) {
      historyScope = scope;
      actionErrorMessage = null;
      return notifyHistory();
    },

    async setKindFilter(kind: ClipboardKind | null) {
      kindFilter = kind;
      actionErrorMessage = null;
      return notifyHistory();
    },

    async setSelectedRecord(id: string | null) {
      selectedRecordId = id;
      return notifyHistory();
    },

    async moveSelection(offset: number) {
      const filtered = computeFiltered();
      if (filtered.length === 0) return buildHistoryState();
      const idx = Math.max(
        0,
        filtered.findIndex((r) => r.id === selectedRecordId)
      );
      const nextIdx = Math.min(Math.max(idx + offset, 0), filtered.length - 1);
      selectedRecordId = filtered[nextIdx].id;
      return notifyHistory();
    },

    async selectRecord(id: string, asPlainText: boolean, copyOnly: boolean) {
      const rec = allRecords.find((r) => r.id === id);
      return performSelect(rec, asPlainText, copyOnly);
    },

    async selectCurrentRecord(asPlainText: boolean) {
      const filtered = computeFiltered();
      const rec = filtered.find((r) => r.id === selectedRecordId) ?? filtered[0];
      return performSelect(rec, asPlainText, false);
    },

    async quickPaste(number: number, asPlainText: boolean) {
      const filtered = computeFiltered();
      if (number < 1 || number > 9 || number > filtered.length) {
        return { success: false, pastedDirectly: false, errorMessage: null };
      }
      const rec = filtered[number - 1];
      selectedRecordId = rec.id;
      return performSelect(rec, asPlainText, false);
    },

    async toggleFavorite(id: string) {
      const idx = allRecords.findIndex((r) => r.id === id);
      if (idx >= 0) {
        allRecords[idx] = { ...allRecords[idx], isFavorite: !allRecords[idx].isFavorite };
        enforceRetention();
      }
      notifySettings();
      return notifyHistory();
    },

    async deleteRecord(id: string) {
      allRecords = allRecords.filter((r) => r.id !== id);
      notifySettings();
      return notifyHistory();
    },

    async clearHistory(includeFavorites: boolean) {
      allRecords = includeFavorites ? [] : allRecords.filter((r) => r.isFavorite);
      notifySettings();
      return notifyHistory();
    },

    async hideHistoryPanel() {
      hideCalled = true;
    },

    async openSettingsWindow() {
      openSettingsCalled = true;
      if (typeof window !== 'undefined' && !isTauriEnvironment()) {
        window.location.hash = '#settings';
      }
    },

    async getSettings() {
      return buildSettings();
    },

    async setLaunchAtLogin(enabled: boolean) {
      settings.launchAtLogin = enabled;
      return notifySettings();
    },

    async setPasteToActiveApplication(enabled: boolean) {
      settings.pasteToActiveApplication = enabled;
      notifyHistory();
      return notifySettings();
    },

    async updateHotKey(keyCode: number, modifiers: number, key?: string) {
      const label = key || String.fromCharCode(keyCode);
      settings.hotKey = {
        key: label,
        keyCode,
        modifiers,
        displayName: formatHotKeyDisplay(modifiers, label),
        isDefault: isDefaultHotKey(keyCode, modifiers),
      };
      settings.hotKeyErrorMessage = null;
      return notifySettings();
    },

    async resetHotKey() {
      settings.hotKey = { ...DEFAULT_HOTKEY };
      settings.hotKeyErrorMessage = null;
      return notifySettings();
    },

    async setRetentionPolicy(maximumRecordCount: number, maximumAgeDays: number) {
      settings.maximumRecordCount = maximumRecordCount;
      settings.maximumAgeDays = maximumAgeDays;
      enforceRetention();
      notifyHistory();
      return notifySettings();
    },

    async setCapturePaused(paused: boolean) {
      settings.isCapturePaused = paused;
      notifyHistory();
      return notifySettings();
    },

    async addExcludedApplication(identifier: string, name: string) {
      const norm = identifier.trim().toLowerCase();
      if (
        norm &&
        !settings.excludedApplications.some((a) => a.identifier.toLowerCase() === norm)
      ) {
        settings.excludedApplications = [
          ...settings.excludedApplications,
          { identifier: norm, name: name.trim() || norm },
        ].sort((a, b) => a.name.localeCompare(b.name));
      }
      return notifySettings();
    },

    async removeExcludedApplication(identifier: string) {
      const norm = identifier.toLowerCase();
      settings.excludedApplications = settings.excludedApplications.filter(
        (a) => a.identifier.toLowerCase() !== norm
      );
      return notifySettings();
    },

    async listRunningApplications() {
      return runningApps.map((a) => ({ ...a }));
    },

    async onHistoryUpdated(handler) {
      historyListeners.add(handler);
      return () => {
        historyListeners.delete(handler);
      };
    },

    async onSettingsUpdated(handler) {
      settingsListeners.add(handler);
      return () => {
        settingsListeners.delete(handler);
      };
    },

    async onPanelShown(handler) {
      shownListeners.add(handler);
      return () => {
        shownListeners.delete(handler);
      };
    },

    async onPanelHidden(handler) {
      hiddenListeners.add(handler);
      return () => {
        hiddenListeners.delete(handler);
      };
    },

    emitPanelHidden() {
      hiddenListeners.forEach((fn) => fn());
    },

    emitPanelShown() {
      const snap = buildHistoryState();
      shownListeners.forEach((fn) => fn(snap));
    },

    emitHistoryUpdated() {
      notifyHistory();
    },

    getLastSelectCall() {
      return lastSelectCall;
    },

    getSelectCallHistory() {
      return [...selectCallHistory];
    },

    wasHideCalled() {
      return hideCalled;
    },

    wasOpenSettingsCalled() {
      return openSettingsCalled;
    },
  };
}

let cachedDefaultApi: MePasteApi | null = null;

export function getDefaultApi(): MePasteApi {
  if (!cachedDefaultApi) {
    cachedDefaultApi = isTauriEnvironment()
      ? new TauriMePasteApi()
      : createMockMePasteApi();
  }
  return cachedDefaultApi;
}
