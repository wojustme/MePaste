import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';
import { createMockMePasteApi } from '../api/tauriApi';
import { SettingsView } from '../views/SettingsView';

describe('SettingsView', () => {
  it('renders General tab with version, launch-at-login, and direct paste toggles', async () => {
    const user = userEvent.setup();
    const api = createMockMePasteApi({
      initialSettings: { appVersion: 'v0.0.8' },
    });
    render(<SettingsView api={api} />);

    expect(await screen.findByTestId('app-version')).toHaveTextContent('v0.0.8');

    const launchSwitch = screen.getByRole('switch', { name: '登录时自动启动' });
    expect(launchSwitch).toHaveAttribute('aria-checked', 'false');
    await user.click(launchSwitch);
    await waitFor(() => {
      expect(launchSwitch).toHaveAttribute('aria-checked', 'true');
    });

    const pasteSwitch = screen.getByRole('switch', { name: '选中记录后直接粘贴到原应用' });
    expect(pasteSwitch).toHaveAttribute('aria-checked', 'true');
    await user.click(pasteSwitch);
    await waitFor(() => {
      expect(pasteSwitch).toHaveAttribute('aria-checked', 'false');
      expect(screen.getByText('仅复制模式')).toBeInTheDocument();
    });
  });

  it('validates and persists Windows hotkeys and resets to default', async () => {
    const user = userEvent.setup();
    const api = createMockMePasteApi();
    render(<SettingsView api={api} initialTab="shortcut" />);

    const recorder = await screen.findByTestId('hotkey-recorder');
    expect(recorder).toHaveTextContent('Ctrl+Shift+V');

    // Start recording and press an invalid unmodified key
    await user.click(recorder);
    expect(recorder).toHaveTextContent('请按下组合键…');
    fireEvent.keyDown(recorder, { key: 'k', code: 'KeyK' });
    expect(await screen.findByRole('alert')).toHaveTextContent('至少需要包含');

    // Press valid Alt+Shift+K combo
    fireEvent.keyDown(recorder, {
      key: 'K',
      code: 'KeyK',
      altKey: true,
      shiftKey: true,
    });
    await waitFor(() => {
      expect(recorder).toHaveTextContent('Alt+Shift+K');
    });

    // Reset back to default
    const resetBtn = screen.getByRole('button', { name: '恢复默认' });
    expect(resetBtn).not.toBeDisabled();
    await user.click(resetBtn);
    await waitFor(() => {
      expect(recorder).toHaveTextContent('Ctrl+Shift+V');
      expect(resetBtn).toBeDisabled();
    });
  });

  it('clears ordinary history while keeping favorites, and deletes all after explicit confirmation', async () => {
    const user = userEvent.setup();
    const api = createMockMePasteApi();
    render(<SettingsView api={api} initialTab="history" />);

    expect(await screen.findByTestId('ordinary-count')).toHaveTextContent('5');
    expect(screen.getByTestId('favorite-count')).toHaveTextContent('2');

    // Clear ordinary history only
    await user.click(screen.getByRole('button', { name: '清空普通历史…' }));
    expect(screen.getByRole('dialog')).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: '清空历史' }));

    await waitFor(() => {
      expect(screen.getByTestId('ordinary-count')).toHaveTextContent('0');
      expect(screen.getByTestId('favorite-count')).toHaveTextContent('2');
    });

    // Delete all including favorites
    await user.click(screen.getByRole('button', { name: '删除全部记录（含收藏）…' }));
    expect(screen.getByRole('dialog')).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: '删除全部' }));

    await waitFor(() => {
      expect(screen.getByTestId('ordinary-count')).toHaveTextContent('0');
      expect(screen.getByTestId('favorite-count')).toHaveTextContent('0');
    });
  });

  it('manages capture pause and excluded Windows applications (manual + running apps picker)', async () => {
    const user = userEvent.setup();
    const api = createMockMePasteApi();
    render(<SettingsView api={api} initialTab="privacy" />);

    // Pause toggle
    const pauseSwitch = await screen.findByRole('switch', { name: '暂停记录剪贴板' });
    await user.click(pauseSwitch);
    await waitFor(() => {
      expect(pauseSwitch).toHaveAttribute('aria-checked', 'true');
      expect(screen.getByText('已暂停记录')).toBeInTheDocument();
    });

    // Existing excluded app
    expect(screen.getByText('1password.exe')).toBeInTheDocument();

    // Add via manual input
    const input = screen.getByLabelText('手动输入要排除的程序名');
    await user.type(input, 'Bitwarden');
    await user.click(screen.getByRole('button', { name: '添加' }));
    expect(await screen.findByText('bitwarden.exe')).toBeInTheDocument();

    // Add via running apps picker
    await user.click(screen.getByRole('button', { name: '从运行中应用选择…' }));
    const keepassChip = await screen.findByRole('button', { name: /KeePassXC/ });
    await user.click(keepassChip);
    const excludedList = screen.getByRole('list', { name: '已排除的应用列表' });
    expect(await within(excludedList).findByText('keepassxc.exe')).toBeInTheDocument();

    // Remove excluded app (it disappears from the excluded list even while still listed in running apps)
    await user.click(screen.getByRole('button', { name: '移除排除：1Password' }));
    await waitFor(() => {
      expect(within(excludedList).queryByText('1password.exe')).not.toBeInTheDocument();
    });
  });
});
