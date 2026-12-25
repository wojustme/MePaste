import React, { useCallback, useEffect, useState } from 'react';
import {
  AlertTriangle,
  Clock,
  Command,
  PauseCircle,
  Settings,
  Shield,
  ShieldCheck,
  Star,
} from 'lucide-react';
import type { MePasteApi } from '../api/tauriApi';
import type { SettingsDto } from '../types';
import {
  BrandIcon,
  ConfirmDialog,
  KeyCapBadge,
  StatusPill,
  ToggleSwitch,
} from '../components/DesignComponents';
import { HotKeyRecorder } from '../components/HotKeyRecorder';
import { ExcludedApplicationsSettings } from '../components/ExcludedApplicationsSettings';

export type SettingsTab = 'general' | 'shortcut' | 'history' | 'privacy';

const TABS: Array<{
  id: SettingsTab;
  title: string;
  accent: string;
  renderIcon: (active: boolean) => React.ReactNode;
}> = [
  {
    id: 'general',
    title: '通用',
    accent: 'var(--accent)',
    renderIcon: (active) => (
      <Settings size={13} style={{ color: active ? 'var(--accent)' : 'currentColor' }} />
    ),
  },
  {
    id: 'shortcut',
    title: '快捷键',
    accent: 'var(--indigo)',
    renderIcon: (active) => (
      <Command size={13} style={{ color: active ? 'var(--indigo)' : 'currentColor' }} />
    ),
  },
  {
    id: 'history',
    title: '历史与收藏',
    accent: 'var(--orange)',
    renderIcon: (active) => (
      <Star
        size={13}
        fill={active ? 'var(--orange)' : 'none'}
        style={{ color: active ? 'var(--orange)' : 'currentColor' }}
      />
    ),
  },
  {
    id: 'privacy',
    title: '隐私',
    accent: 'var(--teal)',
    renderIcon: (active) => (
      <Shield size={13} style={{ color: active ? 'var(--teal)' : 'currentColor' }} />
    ),
  },
];

const AGE_DAY_OPTIONS = [
  { label: '1 天', value: 1 },
  { label: '7 天', value: 7 },
  { label: '30 天', value: 30 },
  { label: '90 天', value: 90 },
  { label: '永久', value: 0 },
];

const RECORD_COUNT_OPTIONS = [
  { label: '100 条', value: 100 },
  { label: '500 条', value: 500 },
  { label: '1,000 条', value: 1000 },
  { label: '5,000 条', value: 5000 },
  { label: '不限制', value: 0 },
];

export interface SettingsViewProps {
  api: MePasteApi;
  initialTab?: SettingsTab;
}

export const SettingsView: React.FC<SettingsViewProps> = ({
  api,
  initialTab = 'general',
}) => {
  const [selectedTab, setSelectedTab] = useState<SettingsTab>(initialTab);
  const [settings, setSettings] = useState<SettingsDto | null>(null);
  const [launchError, setLaunchError] = useState<string | null>(null);
  const [localHotKeyError, setLocalHotKeyError] = useState<string | null>(null);
  const [confirmClearNormal, setConfirmClearNormal] = useState(false);
  const [confirmClearAll, setConfirmClearAll] = useState(false);

  const loadSettings = useCallback(async () => {
    const next = await api.getSettings();
    setSettings(next);
  }, [api]);

  useEffect(() => {
    void loadSettings();
    let unlistenSettings: (() => void) | undefined;
    let unlistenHistory: (() => void) | undefined;
    let mounted = true;

    api.onSettingsUpdated((next) => {
      if (mounted) setSettings(next);
    }).then((fn) => {
      if (mounted) unlistenSettings = fn;
      else fn();
    });

    api.onHistoryUpdated((h) => {
      if (mounted) {
        setSettings((prev) =>
          prev
            ? {
                ...prev,
                totalCount: h.totalCount,
                favoriteCount: h.favoriteCount,
                ordinaryCount: h.ordinaryCount,
                isCapturePaused: h.isCapturePaused,
                pasteToActiveApplication: h.pasteToActiveApplication,
              }
            : prev
        );
      }
    }).then((fn) => {
      if (mounted) unlistenHistory = fn;
      else fn();
    });

    return () => {
      mounted = false;
      unlistenSettings?.();
      unlistenHistory?.();
    };
  }, [api, loadSettings]);

  const handleToggleLaunchAtLogin = async (enabled: boolean) => {
    setLaunchError(null);
    try {
      const next = await api.setLaunchAtLogin(enabled);
      setSettings(next);
    } catch (err) {
      setLaunchError(
        typeof err === 'string'
          ? err
          : err instanceof Error
            ? err.message
            : '无法更新开机自启动注册表项。'
      );
    }
  };

  const handleToggleDirectPaste = async (enabled: boolean) => {
    const next = await api.setPasteToActiveApplication(enabled);
    setSettings(next);
  };

  const handleUpdateHotKey = async (keyCode: number, modifiers: number, key: string) => {
    setLocalHotKeyError(null);
    const next = await api.updateHotKey(keyCode, modifiers, key);
    setSettings(next);
  };

  const handleResetHotKey = async () => {
    setLocalHotKeyError(null);
    const next = await api.resetHotKey();
    setSettings(next);
  };

  const handleRetentionChange = async (maxCount: number, maxAgeDays: number) => {
    const next = await api.setRetentionPolicy(maxCount, maxAgeDays);
    setSettings(next);
  };

  const handleClearHistory = async (includeFavorites: boolean) => {
    await api.clearHistory(includeFavorites);
    const next = await api.getSettings();
    setSettings(next);
  };

  const handleTogglePaused = async (paused: boolean) => {
    const next = await api.setCapturePaused(paused);
    setSettings(next);
  };

  const handleAddExcluded = async (identifier: string, name: string) => {
    const next = await api.addExcludedApplication(identifier, name);
    setSettings(next);
  };

  const handleRemoveExcluded = async (identifier: string) => {
    const next = await api.removeExcludedApplication(identifier);
    setSettings(next);
  };

  if (!settings) {
    return (
      <div className="settings-shell">
        <div className="empty-state">
          <span className="spinner" aria-hidden="true" />
          <p className="empty-state__detail">正在加载设置…</p>
        </div>
      </div>
    );
  }

  const hotKeyError = localHotKeyError ?? settings.hotKeyErrorMessage;
  const ordinaryProgress =
    settings.maximumRecordCount > 0
      ? Math.min(1, settings.ordinaryCount / settings.maximumRecordCount)
      : null;

  return (
    <div className="settings-shell" data-testid="settings-view">
      {/* Header */}
      <header className="settings-header">
        <div className="settings-header__top">
          <BrandIcon size="lg" />
          <div className="settings-header__meta">
            <div className="settings-header__title-row">
              <h1 className="settings-header__title">MePaste 设置</h1>
              <span className="version-pill" data-testid="app-version">
                {settings.appVersion}
              </span>
            </div>
            <p className="settings-header__subtitle">轻量、私密的本地剪贴板历史工具</p>
          </div>
          <span className="settings-header__spacer" />
          {settings.isCapturePaused ? (
            <StatusPill
              title="已暂停记录"
              tint="orange"
              icon={<PauseCircle size={11} />}
            />
          ) : (
            <StatusPill title="正在记录" tint="green" />
          )}
        </div>

        <nav className="settings-tabs" role="tablist" aria-label="设置分类">
          {TABS.map((tab) => {
            const active = selectedTab === tab.id;
            return (
              <button
                key={tab.id}
                type="button"
                role="tab"
                aria-selected={active}
                className={`settings-tab${active ? ' settings-tab--active' : ''}`}
                onClick={() => setSelectedTab(tab.id)}
              >
                {tab.renderIcon(active)}
                <span>{tab.title}</span>
              </button>
            );
          })}
        </nav>
      </header>

      {/* Body */}
      <main className="settings-body">
        {selectedTab === 'general' && (
          <>
            <section className="settings-section">
              <h2 className="settings-section__title">启动与运行</h2>
              <div className="settings-card">
                <div className="settings-row">
                  <div className="settings-row__label">
                    <span className="settings-row__title">登录时自动启动</span>
                    <p className="settings-row__desc">
                      开启后将在当前用户的 Windows 启动项（HKCU\...\Run）中注册当前便携程序路径。
                    </p>
                    {launchError && (
                      <p className="settings-error">
                        <AlertTriangle size={12} />
                        <span>{launchError}</span>
                      </p>
                    )}
                  </div>
                  <ToggleSwitch
                    checked={settings.launchAtLogin}
                    onChange={(v) => void handleToggleLaunchAtLogin(v)}
                    ariaLabel="登录时自动启动"
                  />
                </div>
              </div>
            </section>

            <section className="settings-section">
              <h2 className="settings-section__title">粘贴方式</h2>
              <div className="settings-card">
                <div className="settings-row">
                  <div className="settings-row__label">
                    <span className="settings-row__title">选中记录后直接粘贴到原应用</span>
                    <p className="settings-row__desc">
                      关闭此选项或无法恢复原窗口焦点时，仍会复制到剪贴板并返回原应用，按 Ctrl+V 即可粘贴。
                    </p>
                  </div>
                  <ToggleSwitch
                    checked={settings.pasteToActiveApplication}
                    onChange={(v) => void handleToggleDirectPaste(v)}
                    ariaLabel="选中记录后直接粘贴到原应用"
                  />
                </div>
                <div className="settings-row">
                  <div className="settings-row__label">
                    <span className="settings-row__title">当前粘贴模式</span>
                  </div>
                  <StatusPill
                    title={settings.pasteToActiveApplication ? '直接粘贴已就绪' : '仅复制模式'}
                    tint={settings.pasteToActiveApplication ? 'green' : 'secondary'}
                  />
                </div>
              </div>
            </section>

            <section className="settings-section">
              <h2 className="settings-section__title">关于 MePaste</h2>
              <div className="settings-card">
                <div className="settings-row">
                  <div className="settings-row__label">
                    <span className="settings-row__title">当前版本</span>
                    <p className="settings-row__desc">
                      历史数据仅保存在本机 %APPDATA%\MePaste\history.json，不上传云端。
                    </p>
                  </div>
                  <span className="version-pill">{settings.appVersion}</span>
                </div>
              </div>
            </section>
          </>
        )}

        {selectedTab === 'shortcut' && (
          <>
            <section className="settings-section">
              <h2 className="settings-section__title">全局快捷键</h2>
              <div className="settings-card">
                <div className="settings-row">
                  <div className="settings-row__label">
                    <span className="settings-row__title">显示剪贴板历史</span>
                  </div>
                  <HotKeyRecorder
                    hotKey={settings.hotKey}
                    onChange={handleUpdateHotKey}
                    onValidationError={setLocalHotKeyError}
                  />
                </div>
                <div className="settings-row">
                  {hotKeyError ? (
                    <p className="settings-error" role="alert">
                      <AlertTriangle size={13} />
                      <span>{hotKeyError}</span>
                    </p>
                  ) : (
                    <p className="settings-row__desc">
                      点击录制框后，按下包含 Ctrl / Alt / Shift / Win 的组合键即可修改（Esc 取消）。
                    </p>
                  )}
                  <button
                    type="button"
                    className="btn"
                    disabled={settings.hotKey.isDefault}
                    onClick={() => void handleResetHotKey()}
                  >
                    恢复默认
                  </button>
                </div>
              </div>
            </section>

            <section className="settings-section">
              <h2 className="settings-section__title">历史面板内快捷键</h2>
              <div className="settings-card">
                <div className="settings-row">
                  <span className="settings-row__title">选择上一条 / 下一条记录</span>
                  <div style={{ display: 'flex', gap: '4px' }}>
                    <KeyCapBadge text="←" />
                    <KeyCapBadge text="→" />
                  </div>
                </div>
                <div className="settings-row">
                  <span className="settings-row__title">粘贴 / 复制选中记录</span>
                  <KeyCapBadge text="Enter" />
                </div>
                <div className="settings-row">
                  <span className="settings-row__title">以纯文本粘贴 / 复制</span>
                  <div style={{ display: 'flex', gap: '4px' }}>
                    <KeyCapBadge text="Shift" />
                    <KeyCapBadge text="Enter" />
                  </div>
                </div>
                <div className="settings-row">
                  <span className="settings-row__title">快速使用前九条记录</span>
                  <div style={{ display: 'flex', alignItems: 'center', gap: '4px' }}>
                    <KeyCapBadge text="Ctrl+1" />
                    <span className="settings-row__desc">…</span>
                    <KeyCapBadge text="Ctrl+9" />
                  </div>
                </div>
                <div className="settings-row">
                  <span className="settings-row__title">前九条记录转为纯文本</span>
                  <div style={{ display: 'flex', alignItems: 'center', gap: '4px' }}>
                    <KeyCapBadge text="Shift+Ctrl+1" />
                    <span className="settings-row__desc">…</span>
                    <KeyCapBadge text="Shift+Ctrl+9" />
                  </div>
                </div>
                <div className="settings-row">
                  <span className="settings-row__title">清除搜索 / 筛选或关闭面板</span>
                  <KeyCapBadge text="Esc" />
                </div>
                <div className="settings-row">
                  <p className="settings-row__desc">
                    编号始终对应当前列表（包括搜索结果、类型筛选和收藏）的前九条记录。图片等无法转为纯文本的内容不会覆盖剪贴板。
                  </p>
                </div>
              </div>
            </section>
          </>
        )}

        {selectedTab === 'history' && (
          <>
            <div className="metrics-grid">
              <div className="metric-card metric-card--blue">
                <div className="metric-card__head">
                  <Clock size={12.5} style={{ color: 'var(--accent)' }} />
                  <span>普通历史</span>
                </div>
                <div className="metric-card__value-row">
                  <span className="metric-card__value" data-testid="ordinary-count">
                    {settings.ordinaryCount}
                  </span>
                  <span className="metric-card__unit">
                    {settings.maximumRecordCount > 0
                      ? `/ ${settings.maximumRecordCount} 条`
                      : '条 · 无上限'}
                  </span>
                </div>
                {ordinaryProgress !== null && (
                  <div className="metric-progress">
                    <div
                      className={`metric-progress__fill${
                        ordinaryProgress > 0.9 ? ' metric-progress__fill--warn' : ''
                      }`}
                      style={{ width: `${Math.round(ordinaryProgress * 100)}%` }}
                    />
                  </div>
                )}
              </div>

              <div className="metric-card metric-card--orange">
                <div className="metric-card__head">
                  <Star size={12.5} fill="var(--orange)" style={{ color: 'var(--orange)' }} />
                  <span>永久收藏</span>
                </div>
                <div className="metric-card__value-row">
                  <span className="metric-card__value" data-testid="favorite-count">
                    {settings.favoriteCount}
                  </span>
                  <span className="metric-card__unit">条 · 不占历史配额</span>
                </div>
              </div>
            </div>

            <section className="settings-section">
              <h2 className="settings-section__title">普通历史容量策略</h2>
              <div className="settings-card">
                <div className="settings-row">
                  <label htmlFor="max-age-select" className="settings-row__title">
                    最长保留时间
                  </label>
                  <select
                    id="max-age-select"
                    className="settings-select"
                    value={settings.maximumAgeDays}
                    onChange={(e) =>
                      void handleRetentionChange(
                        settings.maximumRecordCount,
                        Number(e.target.value)
                      )
                    }
                  >
                    {AGE_DAY_OPTIONS.map((opt) => (
                      <option key={opt.value} value={opt.value}>
                        {opt.label}
                      </option>
                    ))}
                  </select>
                </div>

                <div className="settings-row">
                  <label htmlFor="max-count-select" className="settings-row__title">
                    最大记录数量
                  </label>
                  <select
                    id="max-count-select"
                    className="settings-select"
                    value={settings.maximumRecordCount}
                    onChange={(e) =>
                      void handleRetentionChange(
                        Number(e.target.value),
                        settings.maximumAgeDays
                      )
                    }
                  >
                    {RECORD_COUNT_OPTIONS.map((opt) => (
                      <option key={opt.value} value={opt.value}>
                        {opt.label}
                      </option>
                    ))}
                  </select>
                </div>

                <div className="settings-row">
                  <p className="settings-row__desc">
                    普通历史同时受时间和数量限制。收藏永久保留，不占普通历史额度；取消收藏后将重新按容量策略清理。
                  </p>
                </div>
              </div>
            </section>

            <section className="settings-section">
              <h2 className="settings-section__title">数据清理</h2>
              <div className="settings-card">
                <div className="settings-row" style={{ justifyContent: 'flex-start', gap: '10px' }}>
                  <button
                    type="button"
                    className="btn btn--danger"
                    disabled={settings.ordinaryCount === 0}
                    onClick={() => setConfirmClearNormal(true)}
                  >
                    清空普通历史…
                  </button>
                  <button
                    type="button"
                    className="btn btn--danger"
                    disabled={settings.totalCount === 0}
                    onClick={() => setConfirmClearAll(true)}
                  >
                    删除全部记录（含收藏）…
                  </button>
                </div>
              </div>
            </section>
          </>
        )}

        {selectedTab === 'privacy' && (
          <>
            <section className="settings-section">
              <h2 className="settings-section__title">采集控制</h2>
              <div className="settings-card">
                <div className="settings-row">
                  <div className="settings-row__label">
                    <span className="settings-row__title">暂停记录剪贴板</span>
                    <p className="settings-row__desc">
                      暂停不影响使用已有历史；恢复时不会补录暂停期间的内容。重启应用后仍保持暂停。
                    </p>
                  </div>
                  <ToggleSwitch
                    checked={settings.isCapturePaused}
                    onChange={(v) => void handleTogglePaused(v)}
                    ariaLabel="暂停记录剪贴板"
                  />
                </div>
              </div>
            </section>

            <section className="settings-section">
              <h2 className="settings-section__title">不记录这些应用</h2>
              <div className="settings-card">
                <div className="settings-row settings-row--stacked">
                  <ExcludedApplicationsSettings
                    excludedApplications={settings.excludedApplications}
                    onAdd={handleAddExcluded}
                    onRemove={handleRemoveExcluded}
                    onListRunningApps={() => api.listRunningApplications()}
                  />
                  <p className="settings-row__desc">
                    按采集时的前台应用进程（.exe）判断，仅影响新复制的内容，不会删除已有历史。浏览器内的敏感内容可通过排除整个浏览器来保护。
                  </p>
                </div>
              </div>
            </section>

            <div className="privacy-shield-note">
              <ShieldCheck size={17} className="privacy-shield-note__icon" />
              <p className="privacy-shield-note__text">
                自动忽略带有敏感、临时或自动生成标记的剪贴板内容（包括 Windows 的 ExcludeClipboardContentFromMonitorProcessing、CanIncludeInClipboardHistory、Clipboard Viewer Ignore 及密码管理器标记）。未标记的敏感内容无法保证识别，请使用应用排除或暂停记录。所有历史均仅保存在本机。
              </p>
            </div>
          </>
        )}
      </main>

      <ConfirmDialog
        open={confirmClearNormal}
        title="清空普通历史？"
        message="收藏会保留，其余记录将被删除。此操作不可撤销。"
        confirmLabel="清空历史"
        onCancel={() => setConfirmClearNormal(false)}
        onConfirm={() => {
          setConfirmClearNormal(false);
          void handleClearHistory(false);
        }}
      />

      <ConfirmDialog
        open={confirmClearAll}
        title="删除全部记录及收藏？"
        message="这也会删除永久收藏，且不可撤销。"
        confirmLabel="删除全部"
        onCancel={() => setConfirmClearAll(false)}
        onConfirm={() => {
          setConfirmClearAll(false);
          void handleClearHistory(true);
        }}
      />
    </div>
  );
};
