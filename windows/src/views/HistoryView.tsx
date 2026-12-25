import React, { useCallback, useEffect, useRef, useState } from 'react';
import {
  AlertTriangle,
  AlignLeft,
  ClipboardList,
  Clock,
  Files,
  Image as ImageIcon,
  LayoutGrid,
  Pause,
  PauseCircle,
  Play,
  Search,
  Settings,
  Star,
  XCircle,
} from 'lucide-react';
import type { MePasteApi } from '../api/tauriApi';
import type {
  ClipboardKind,
  ClipboardRecordDto,
  HistoryScope,
  HistoryStateDto,
} from '../types';
import { DEFAULT_HOTKEY } from '../utils/hotKey';
import {
  isPrintableSearchTrigger,
  resolveHistoryKeyboardAction,
} from '../utils/keyboardAction';
import { ClipboardCard } from '../components/ClipboardCard';
import { ContextMenu, type ContextMenuState } from '../components/ContextMenu';
import { BrandIcon, KeyCapBadge, StatusPill } from '../components/DesignComponents';

const KIND_CHIPS: Array<{
  kind: ClipboardKind | null;
  title: string;
  renderIcon: () => React.ReactNode;
}> = [
  { kind: null, title: '全部', renderIcon: () => <LayoutGrid size={11.5} /> },
  { kind: 'text', title: '文本', renderIcon: () => <AlignLeft size={11.5} /> },
  { kind: 'image', title: '图片', renderIcon: () => <ImageIcon size={11.5} /> },
  { kind: 'files', title: '文件', renderIcon: () => <Files size={11.5} /> },
];

export interface HistoryViewProps {
  api: MePasteApi;
  searchDebounceMs?: number;
}

export const HistoryView: React.FC<HistoryViewProps> = ({
  api,
  searchDebounceMs = 80,
}) => {
  const [state, setState] = useState<HistoryStateDto | null>(null);
  const [hotKeyDisplayName, setHotKeyDisplayName] = useState<string>(
    DEFAULT_HOTKEY.displayName
  );
  const [searchInput, setSearchInput] = useState('');
  const [isFiltering, setIsFiltering] = useState(false);
  const [isPanelVisible, setIsPanelVisible] = useState(true);
  const [referenceDate, setReferenceDate] = useState<Date>(() => new Date());
  const [contextMenu, setContextMenu] = useState<ContextMenuState | null>(null);
  const [localError, setLocalError] = useState<string | null>(null);
  const [thumbnailCache, setThumbnailCache] = useState<Record<string, string | null>>({});

  const searchInputRef = useRef<HTMLInputElement>(null);
  const stripRef = useRef<HTMLDivElement>(null);
  const cardRefs = useRef<Map<string, HTMLElement>>(new Map());
  const searchDebounceTimer = useRef<number | null>(null);
  const searchSeqRef = useRef(0);
  const isFilteringRef = useRef(false);
  const stateRef = useRef<HistoryStateDto | null>(null);
  const searchInputValueRef = useRef('');
  const contextMenuRef = useRef<ContextMenuState | null>(null);

  isFilteringRef.current = isFiltering;
  stateRef.current = state;
  searchInputValueRef.current = searchInput;
  contextMenuRef.current = contextMenu;

  const applyHistoryState = useCallback(
    (next: HistoryStateDto, options?: { forceSyncSearch?: boolean }) => {
      setState(next);
      setLocalError(next.actionErrorMessage);
      if (options?.forceSyncSearch) {
        if (searchDebounceTimer.current !== null) {
          window.clearTimeout(searchDebounceTimer.current);
          searchDebounceTimer.current = null;
        }
        setIsFiltering(false);
        setSearchInput(next.searchText);
        return;
      }
      if (searchDebounceTimer.current !== null || isFilteringRef.current) {
        // Preserve in-progress search typing during debounce / in-flight search
        return;
      }
      setSearchInput((current) =>
        current === next.searchText ? current : next.searchText
      );
    },
    []
  );

  // Initial load + Tauri event subscriptions
  useEffect(() => {
    let mounted = true;
    const unlisteners: Array<() => void> = [];

    void api.getHistoryState().then((initial) => {
      if (mounted) {
        setState(initial);
        setSearchInput(initial.searchText);
        setLocalError(initial.actionErrorMessage);
      }
    });

    void api.getSettings().then((settings) => {
      if (mounted && settings.hotKey?.displayName) {
        setHotKeyDisplayName(settings.hotKey.displayName);
      }
    });

    const register = async () => {
      const u1 = await api.onHistoryUpdated((next) => {
        if (mounted) applyHistoryState(next);
      });
      const u2 = await api.onSettingsUpdated((settings) => {
        if (mounted && settings.hotKey?.displayName) {
          setHotKeyDisplayName(settings.hotKey.displayName);
        }
      });
      const u3 = await api.onPanelShown((next) => {
        if (!mounted) return;
        setIsPanelVisible(true);
        setReferenceDate(new Date());
        setContextMenu(null);
        applyHistoryState(next, { forceSyncSearch: true });
      });
      const u4 = await api.onPanelHidden(() => {
        if (!mounted) return;
        // Release heavy DOM & image preview memory while panel is hidden
        if (searchDebounceTimer.current !== null) {
          window.clearTimeout(searchDebounceTimer.current);
          searchDebounceTimer.current = null;
        }
        setContextMenu(null);
        setThumbnailCache({});
        cardRefs.current.clear();
        setIsPanelVisible(false);
      });

      if (mounted) {
        unlisteners.push(u1, u2, u3, u4);
      } else {
        u1();
        u2();
        u3();
        u4();
      }
    };

    void register();

    return () => {
      mounted = false;
      if (searchDebounceTimer.current !== null) {
        window.clearTimeout(searchDebounceTimer.current);
      }
      unlisteners.forEach((fn) => fn());
    };
  }, [api, applyHistoryState]);

  // Refresh relative timestamps every 30s only while visible
  useEffect(() => {
    if (!isPanelVisible) return;
    const timer = window.setInterval(() => {
      setReferenceDate(new Date());
    }, 30_000);
    return () => window.clearInterval(timer);
  }, [isPanelVisible]);

  // Auto-scroll selected card into view
  useEffect(() => {
    if (!isPanelVisible || !state?.selectedRecordId) return;
    const el = cardRefs.current.get(state.selectedRecordId);
    if (el && typeof el.scrollIntoView === 'function') {
      el.scrollIntoView({
        behavior: 'smooth',
        inline: 'center',
        block: 'nearest',
      });
    }
  }, [state?.selectedRecordId, isPanelVisible]);

  // Trigger debounced search query
  const scheduleSearch = useCallback(
    (nextText: string) => {
      setSearchInput(nextText);
      setLocalError(null);
      if (searchDebounceTimer.current !== null) {
        window.clearTimeout(searchDebounceTimer.current);
        searchDebounceTimer.current = null;
      }

      const seq = ++searchSeqRef.current;
      const trimmed = nextText.trim();
      if (!trimmed) {
        setIsFiltering(false);
        void api.setSearchText('').then((nextState) => {
          if (seq === searchSeqRef.current) {
            setState(nextState);
          }
        });
        return;
      }

      setIsFiltering(true);
      searchDebounceTimer.current = window.setTimeout(() => {
        searchDebounceTimer.current = null;
        void api.setSearchText(nextText).then((nextState) => {
          if (seq === searchSeqRef.current) {
            setState(nextState);
            setIsFiltering(false);
          }
        });
      }, searchDebounceMs);
    },
    [api, searchDebounceMs]
  );

  const clearSearchImmediately = useCallback(() => {
    scheduleSearch('');
  }, [scheduleSearch]);

  const handleScopeChange = useCallback(
    async (scope: HistoryScope) => {
      setLocalError(null);
      const next = await api.setHistoryScope(scope);
      setState(next);
    },
    [api]
  );

  const handleKindChange = useCallback(
    async (kind: ClipboardKind | null) => {
      setLocalError(null);
      const currentKind = stateRef.current?.kindFilter ?? null;
      const nextKind = kind !== null && currentKind === kind ? null : kind;
      const next = await api.setKindFilter(nextKind);
      setState(next);
    },
    [api]
  );

  const handleTogglePaused = useCallback(async () => {
    const currentlyPaused = stateRef.current?.isCapturePaused ?? false;
    await api.setCapturePaused(!currentlyPaused);
    const next = await api.getHistoryState();
    setState(next);
  }, [api]);

  const handleSelectRecord = useCallback(
    async (record: ClipboardRecordDto, asPlainText = false, copyOnly = false) => {
      if (isFilteringRef.current) return;
      setLocalError(null);
      const result = await api.selectRecord(record.id, asPlainText, copyOnly);
      if (!result.success && result.errorMessage) {
        setLocalError(result.errorMessage);
      }
    },
    [api]
  );

  const handleToggleFavorite = useCallback(
    async (record: ClipboardRecordDto) => {
      const next = await api.toggleFavorite(record.id);
      setState(next);
    },
    [api]
  );

  const handleDeleteRecord = useCallback(
    async (record: ClipboardRecordDto) => {
      const next = await api.deleteRecord(record.id);
      setThumbnailCache((prev) => {
        if (!(record.id in prev)) return prev;
        const copy = { ...prev };
        delete copy[record.id];
        return copy;
      });
      setState(next);
    },
    [api]
  );

  const handleRequestThumbnail = useCallback(
    async (id: string): Promise<string | null> => {
      const url = await api.getRecordThumbnail(id);
      setThumbnailCache((prev) => ({ ...prev, [id]: url }));
      return url;
    },
    [api]
  );

  // Global window keyboard navigation matching macOS HistoryPanelController
  useEffect(() => {
    if (!isPanelVisible) return;

    const handleKeyDown = (event: KeyboardEvent) => {
      const action = resolveHistoryKeyboardAction(event);
      if (action) {
        event.preventDefault();
        switch (action.type) {
          case 'moveSelection':
            if (!isFilteringRef.current) {
              void api.moveSelection(action.delta).then((next) => setState(next));
            }
            break;

          case 'useSelection':
            if (!isFilteringRef.current) {
              void api.selectCurrentRecord(action.asPlainText).then((res) => {
                if (!res.success && res.errorMessage) {
                  setLocalError(res.errorMessage);
                }
              });
            }
            break;

          case 'quickPaste':
            if (!isFilteringRef.current) {
              void api.quickPaste(action.number, action.asPlainText).then((res) => {
                if (!res.success && res.errorMessage) {
                  setLocalError(res.errorMessage);
                }
              });
            }
            break;

          case 'escape':
            if (contextMenuRef.current) {
              setContextMenu(null);
            } else if (searchInputValueRef.current.trim().length > 0) {
              clearSearchImmediately();
            } else if (stateRef.current?.kindFilter !== null) {
              void api.setKindFilter(null).then((next) => setState(next));
            } else {
              void api.hideHistoryPanel();
            }
            break;
        }
        return;
      }

      // Natural typing focuses search box automatically
      if (
        isPrintableSearchTrigger(event) &&
        document.activeElement !== searchInputRef.current &&
        !(document.activeElement instanceof HTMLInputElement) &&
        !(document.activeElement instanceof HTMLTextAreaElement)
      ) {
        searchInputRef.current?.focus();
      }
    };

    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [api, isPanelVisible, clearSearchImmediately]);

  // Convert vertical mouse wheel to smooth horizontal scrolling in the card strip
  const handleWheel = (e: React.WheelEvent<HTMLDivElement>) => {
    const strip = stripRef.current;
    if (!strip) return;
    if (Math.abs(e.deltaY) > Math.abs(e.deltaX)) {
      strip.scrollLeft += e.deltaY;
    }
  };

  if (!isPanelVisible) {
    return <div data-testid="history-panel-hidden" />;
  }

  if (!state) {
    return (
      <div className="history-dock">
        <div className="empty-state">
          <span className="spinner" aria-hidden="true" />
          <p className="empty-state__detail">正在加载剪贴板历史…</p>
        </div>
      </div>
    );
  }

  const isSearching = searchInput.trim().length > 0;
  const errorMessage = localError ?? state.actionErrorMessage;

  return (
    <div className="history-dock" data-testid="history-panel">
      {/* Header Toolbar */}
      <header className="history-header">
        <div className="history-brand">
          <BrandIcon size="sm" />
          <span className="history-brand__title">MePaste</span>
        </div>

        {/* Scope Switcher */}
        <div className="scope-switcher" role="tablist" aria-label="历史范围">
          <button
            type="button"
            role="tab"
            aria-selected={state.historyScope === 'all'}
            className={`scope-btn${
              state.historyScope === 'all' ? ' scope-btn--active' : ''
            }`}
            onClick={() => void handleScopeChange('all')}
          >
            <Clock
              size={12}
              className={
                state.historyScope === 'all' ? 'scope-btn__icon--accent' : undefined
              }
            />
            <span>全部历史</span>
            <span className="scope-btn__count" data-testid="total-count">
              {state.totalCount}
            </span>
          </button>

          <button
            type="button"
            role="tab"
            aria-selected={state.historyScope === 'favorites'}
            className={`scope-btn${
              state.historyScope === 'favorites' ? ' scope-btn--active' : ''
            }`}
            onClick={() => void handleScopeChange('favorites')}
          >
            <Star
              size={12}
              fill={state.historyScope === 'favorites' ? 'currentColor' : 'none'}
              className={
                state.historyScope === 'favorites' ? 'scope-btn__icon--orange' : undefined
              }
            />
            <span>收藏</span>
            <span className="scope-btn__count" data-testid="favorites-count">
              {state.favoriteCount}
            </span>
          </button>
        </div>

        {/* Kind Filter Chips */}
        <div className="kind-filter-bar" role="group" aria-label="按内容类型筛选">
          {KIND_CHIPS.map((chip) => {
            const active = state.kindFilter === chip.kind;
            return (
              <button
                key={chip.title}
                type="button"
                aria-pressed={active}
                className={`kind-chip${active ? ' kind-chip--active' : ''}`}
                onClick={() => void handleKindChange(chip.kind)}
              >
                {chip.renderIcon()}
                <span>{chip.title}</span>
              </button>
            );
          })}
        </div>

        <span className="history-header__spacer" />

        {/* Search Input */}
        <div className="search-box">
          <Search size={13} className="search-box__icon" aria-hidden="true" />
          <input
            ref={searchInputRef}
            type="text"
            className="search-box__input"
            aria-label="搜索剪贴板记录"
            placeholder={
              state.historyScope === 'favorites' ? '搜索收藏…' : '搜索剪贴板历史…'
            }
            value={searchInput}
            onChange={(e) => scheduleSearch(e.target.value)}
          />
          {isSearching && !isFiltering && (
            <span className="search-box__count" data-testid="search-result-count">
              {state.records.length}
            </span>
          )}
          {searchInput.length > 0 && (
            <button
              type="button"
              className="search-box__clear"
              title="清除搜索"
              aria-label="清除搜索"
              onClick={clearSearchImmediately}
            >
              <XCircle size={13} />
            </button>
          )}
        </div>

        {/* Header Actions */}
        <div className="header-actions">
          <button
            type="button"
            className={`icon-action-btn${
              state.isCapturePaused ? ' icon-action-btn--paused' : ''
            }`}
            title={state.isCapturePaused ? '已暂停记录，点击恢复' : '暂停记录剪贴板'}
            aria-label={state.isCapturePaused ? '恢复记录剪贴板' : '暂停记录剪贴板'}
            onClick={() => void handleTogglePaused()}
          >
            {state.isCapturePaused ? <Play size={13} /> : <Pause size={13} />}
          </button>

          <button
            type="button"
            className="icon-action-btn"
            title="打开 MePaste 设置"
            aria-label="打开设置"
            onClick={() => void api.openSettingsWindow()}
          >
            <Settings size={13.5} />
          </button>
        </div>
      </header>

      <div className="history-divider" />

      {/* Pause Banner when capture is paused */}
      {state.isCapturePaused && (
        <div className="pause-banner" role="status" data-testid="pause-banner">
          <span className="pause-banner__left">
            <PauseCircle size={14} />
            <span>剪贴板记录已暂停，新复制的内容不会被保存</span>
          </span>
          <button
            type="button"
            className="pause-banner__resume"
            onClick={() => void handleTogglePaused()}
          >
            恢复记录
          </button>
        </div>
      )}

      {/* Main Content */}
      <main className="history-content">
        {state.totalCount === 0 ? (
          <div className="empty-state">
            <div
              className={`empty-state__circle ${
                state.isCapturePaused
                  ? 'empty-state__circle--orange'
                  : 'empty-state__circle--accent'
              }`}
            >
              {state.isCapturePaused ? (
                <PauseCircle size={25} />
              ) : (
                <ClipboardList size={25} />
              )}
            </div>
            <h2 className="empty-state__title">暂无剪贴板历史</h2>
            <p className="empty-state__detail">
              {state.isCapturePaused
                ? '当前已暂停记录，恢复后会自动捕获新的复制内容'
                : '复制文本、代码、链接、图片或文件后，会立即出现在这里'}
            </p>
            {state.isCapturePaused && (
              <button
                type="button"
                className="empty-state__btn"
                onClick={() => void handleTogglePaused()}
              >
                恢复记录
              </button>
            )}
          </div>
        ) : isFiltering ? (
          <div className="empty-state">
            <span className="spinner" aria-hidden="true" />
            <p className="empty-state__detail">正在检索历史记录…</p>
          </div>
        ) : state.historyScope === 'favorites' && state.favoriteCount === 0 ? (
          <div className="empty-state">
            <div className="empty-state__circle empty-state__circle--orange">
              <Star size={24} />
            </div>
            <h2 className="empty-state__title">暂无收藏内容</h2>
            <p className="empty-state__detail">
              点击卡片右上角的星标，将常用片段永久保留在收藏中
            </p>
            <button
              type="button"
              className="empty-state__btn"
              onClick={() => void handleScopeChange('all')}
            >
              查看全部历史
            </button>
          </div>
        ) : state.records.length === 0 ? (
          <div className="empty-state">
            <div className="empty-state__circle empty-state__circle--secondary">
              <Search size={23} />
            </div>
            <h2 className="empty-state__title">没有找到匹配的记录</h2>
            <p className="empty-state__detail">
              {state.kindFilter !== null
                ? '当前已按类型筛选，试试切换类型或修改关键词'
                : '换个关键词试试，支持空格分隔多词匹配'}
            </p>
            <button
              type="button"
              className="empty-state__btn"
              onClick={() => {
                clearSearchImmediately();
                if (state.kindFilter !== null) {
                  void api.setKindFilter(null).then((next) => setState(next));
                }
              }}
            >
              清除筛选条件
            </button>
          </div>
        ) : (
          <div
            ref={stripRef}
            className="card-strip"
            data-testid="card-strip"
            onWheel={handleWheel}
          >
            {state.records.map((record) => (
              <ClipboardCard
                key={record.id}
                record={record}
                isSelected={state.selectedRecordId === record.id}
                canPasteDirectly={state.pasteToActiveApplication}
                referenceDate={referenceDate}
                thumbnailUrl={
                  record.id in thumbnailCache ? thumbnailCache[record.id] : undefined
                }
                onRequestThumbnail={handleRequestThumbnail}
                onSelect={() => void handleSelectRecord(record, false, false)}
                onPlainText={() => void handleSelectRecord(record, true, false)}
                onCopyOnly={() => void handleSelectRecord(record, false, true)}
                onToggleFavorite={() => void handleToggleFavorite(record)}
                onDelete={() => void handleDeleteRecord(record)}
                onContextMenu={(e) => {
                  e.preventDefault();
                  void api.setSelectedRecord(record.id).then((next) => setState(next));
                  setContextMenu({ record, x: e.clientX, y: e.clientY });
                }}
                cardRef={(el) => {
                  if (el) cardRefs.current.set(record.id, el);
                  else cardRefs.current.delete(record.id);
                }}
              />
            ))}
          </div>
        )}
      </main>

      <div className="history-divider" />

      {/* Footer Shortcut Hints & Status */}
      <footer className="history-footer">
        <div className="shortcut-hints">
          <span className="shortcut-hint">
            <KeyCapBadge text={hotKeyDisplayName} />
            <span>呼出</span>
          </span>
          <span className="shortcut-hint">
            <KeyCapBadge text="← →" />
            <span>选择</span>
          </span>
          <span className="shortcut-hint">
            <KeyCapBadge text="Enter" />
            <span>{state.pasteToActiveApplication ? '粘贴' : '复制'}</span>
          </span>
          <span className="shortcut-hint">
            <KeyCapBadge text="Shift+Enter" />
            <span>纯文本</span>
          </span>
          <span className="shortcut-hint">
            <KeyCapBadge text="Ctrl+1–9" />
            <span>速贴</span>
          </span>
        </div>

        <div className="footer-status">
          {errorMessage ? (
            <StatusPill
              title={errorMessage}
              tint="red"
              icon={<AlertTriangle size={11} />}
            />
          ) : (
            <>
              {state.isCapturePaused && (
                <StatusPill
                  title="已暂停记录"
                  tint="orange"
                  icon={<PauseCircle size={11} />}
                />
              )}
              {state.pasteToActiveApplication ? (
                <StatusPill title="直接粘贴已就绪" tint="green" />
              ) : (
                <StatusPill title="仅复制模式" tint="secondary" />
              )}
            </>
          )}
        </div>
      </footer>

      {/* Right-click Context Menu */}
      <ContextMenu
        state={contextMenu}
        canPasteDirectly={state.pasteToActiveApplication}
        onClose={() => setContextMenu(null)}
        onSelect={(rec) => void handleSelectRecord(rec, false, false)}
        onPlainText={(rec) => void handleSelectRecord(rec, true, false)}
        onCopyOnly={(rec) => void handleSelectRecord(rec, false, true)}
        onToggleFavorite={(rec) => void handleToggleFavorite(rec)}
        onDelete={(rec) => void handleDeleteRecord(rec)}
      />
    </div>
  );
};
