import React, { useEffect, useMemo, useState } from 'react';
import {
  getDefaultApi,
  resolveRouteFromLocation,
  type MePasteApi,
} from './api/tauriApi';
import { HistoryView } from './views/HistoryView';
import { SettingsView } from './views/SettingsView';

export interface AppProps {
  api?: MePasteApi;
  initialView?: 'history' | 'settings';
}

export const App: React.FC<AppProps> = ({ api: injectedApi, initialView }) => {
  const api = useMemo(() => injectedApi ?? getDefaultApi(), [injectedApi]);
  const [view, setView] = useState<'history' | 'settings'>(
    () => initialView ?? resolveRouteFromLocation() ?? 'history'
  );

  useEffect(() => {
    if (initialView) return;
    let mounted = true;
    void api.getWindowLabel().then((resolved) => {
      if (mounted) setView(resolved);
    });

    const handleHashChange = () => {
      const next = resolveRouteFromLocation();
      if (next) setView(next);
    };
    window.addEventListener('hashchange', handleHashChange);
    return () => {
      mounted = false;
      window.removeEventListener('hashchange', handleHashChange);
    };
  }, [api, initialView]);

  // In Tauri production/dev runtime, render the exact window view full-bleed
  if (api.isTauri) {
    return view === 'settings' ? (
      <SettingsView api={api} />
    ) : (
      <HistoryView api={api} />
    );
  }

  // In standalone browser preview mode (e.g. macOS Vite preview), provide a subtle
  // view toggle and bottom-anchored stage so reviewers can inspect both views easily.
  const switchView = (target: 'history' | 'settings') => {
    setView(target);
    window.location.hash = `#${target}`;
  };

  return (
    <>
      <div className="preview-mode-bar" aria-label="预览视图切换">
        <button
          type="button"
          className={`preview-mode-bar__btn${
            view === 'history' ? ' preview-mode-bar__btn--active' : ''
          }`}
          onClick={() => switchView('history')}
        >
          历史面板
        </button>
        <button
          type="button"
          className={`preview-mode-bar__btn${
            view === 'settings' ? ' preview-mode-bar__btn--active' : ''
          }`}
          onClick={() => switchView('settings')}
        >
          设置窗口
        </button>
      </div>

      {view === 'settings' ? (
        <SettingsView api={api} />
      ) : (
        <div className="preview-dock-stage">
          <div className="preview-dock-stage__panel">
            <HistoryView api={api} />
          </div>
        </div>
      )}
    </>
  );
};

export default App;
