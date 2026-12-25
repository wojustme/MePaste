import React, { useCallback, useEffect, useState } from 'react';
import {
  AppWindow,
  CheckCircle2,
  MinusCircle,
  Plus,
  RefreshCw,
} from 'lucide-react';
import type { ExcludedApplicationDto, RunningApplicationDto } from '../types';
import { normalizeExecutableIdentifier } from '../utils/visualCategory';

export interface ExcludedApplicationsSettingsProps {
  excludedApplications: ExcludedApplicationDto[];
  onAdd: (identifier: string, name: string) => Promise<void>;
  onRemove: (identifier: string) => Promise<void>;
  onListRunningApps: () => Promise<RunningApplicationDto[]>;
}

export const ExcludedApplicationsSettings: React.FC<ExcludedApplicationsSettingsProps> = ({
  excludedApplications,
  onAdd,
  onRemove,
  onListRunningApps,
}) => {
  const [manualInput, setManualInput] = useState('');
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [showRunningPicker, setShowRunningPicker] = useState(false);
  const [runningApps, setRunningApps] = useState<RunningApplicationDto[]>([]);
  const [loadingRunning, setLoadingRunning] = useState(false);

  const excludedSet = new Set(
    excludedApplications.map((a) => a.identifier.toLowerCase())
  );

  const loadRunningApps = useCallback(async () => {
    setLoadingRunning(true);
    try {
      const apps = await onListRunningApps();
      setRunningApps(apps);
    } catch {
      setErrorMsg('无法获取当前运行的应用列表。');
    } finally {
      setLoadingRunning(false);
    }
  }, [onListRunningApps]);

  useEffect(() => {
    if (showRunningPicker) {
      void loadRunningApps();
    }
  }, [showRunningPicker, loadRunningApps]);

  const handleManualSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setErrorMsg(null);
    const normalized = normalizeExecutableIdentifier(manualInput);
    if (!normalized) {
      setErrorMsg('请输入有效的 Windows 可执行文件名（如 1password.exe 或完整路径）。');
      return;
    }
    if (excludedSet.has(normalized.identifier)) {
      setErrorMsg(`${normalized.identifier} 已在排除列表中。`);
      return;
    }
    await onAdd(normalized.identifier, normalized.name);
    setManualInput('');
  };

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: '10px' }}>
      {excludedApplications.length === 0 ? (
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            gap: '8px',
            color: 'var(--text-secondary)',
            fontSize: '12.5px',
            padding: '2px 0',
          }}
        >
          <CheckCircle2 size={15} />
          <span>尚未排除任何应用</span>
        </div>
      ) : (
        <div className="excluded-list" role="list" aria-label="已排除的应用列表">
          {excludedApplications.map((app) => (
            <div key={app.identifier} role="listitem" className="excluded-row">
              <span className="excluded-row__icon" aria-hidden="true">
                <AppWindow size={15} />
              </span>
              <div className="excluded-row__info">
                <span className="excluded-row__name">{app.name}</span>
                <span className="excluded-row__id">{app.identifier}</span>
              </div>
              <button
                type="button"
                className="excluded-row__remove"
                title={`恢复记录 ${app.name}`}
                aria-label={`移除排除：${app.name}`}
                onClick={() => void onRemove(app.identifier)}
              >
                <MinusCircle size={15} />
              </button>
            </div>
          ))}
        </div>
      )}

      <form className="excluded-add-bar" onSubmit={handleManualSubmit}>
        <input
          type="text"
          className="settings-input"
          placeholder="输入程序名（如 keepassxc.exe）或路径…"
          aria-label="手动输入要排除的程序名"
          value={manualInput}
          onChange={(e) => {
            setManualInput(e.target.value);
            if (errorMsg) setErrorMsg(null);
          }}
        />
        <button type="submit" className="btn btn--primary">
          <Plus size={13} />
          <span>添加</span>
        </button>
        <button
          type="button"
          className="btn"
          onClick={() => setShowRunningPicker((prev) => !prev)}
        >
          <AppWindow size={13} />
          <span>{showRunningPicker ? '收起运行中应用' : '从运行中应用选择…'}</span>
        </button>
      </form>

      {errorMsg && <p className="settings-error">{errorMsg}</p>}

      {showRunningPicker && (
        <div className="running-apps-panel">
          <div className="running-apps-panel__head">
            <span>选择正在运行的 Windows 应用</span>
            <button
              type="button"
              className="btn"
              style={{ height: '24px', padding: '0 8px', fontSize: '11px' }}
              onClick={() => void loadRunningApps()}
              disabled={loadingRunning}
            >
              <RefreshCw size={11} />
              <span>刷新</span>
            </button>
          </div>

          {loadingRunning ? (
            <span className="settings-row__desc">正在扫描运行中的应用…</span>
          ) : runningApps.length === 0 ? (
            <span className="settings-row__desc">未检测到可排除的前台应用。</span>
          ) : (
            <div className="running-apps-grid">
              {runningApps.map((app) => {
                const alreadyExcluded = excludedSet.has(app.identifier.toLowerCase());
                return (
                  <button
                    key={app.identifier}
                    type="button"
                    className="running-app-chip"
                    disabled={alreadyExcluded}
                    title={app.executablePath ?? app.identifier}
                    onClick={() => void onAdd(app.identifier, app.name)}
                  >
                    <span>{app.name}</span>
                    <span style={{ opacity: 0.65, fontFamily: 'var(--font-mono)', fontSize: '10.5px' }}>
                      {alreadyExcluded ? '已排除' : app.identifier}
                    </span>
                  </button>
                );
              })}
            </div>
          )}
        </div>
      )}
    </div>
  );
};
