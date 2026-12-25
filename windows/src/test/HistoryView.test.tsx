import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';
import { createMockMePasteApi } from '../api/tauriApi';
import { HistoryView } from '../views/HistoryView';

describe('HistoryView', () => {
  it('renders records with numbered badges, RTF tag, source app badge, and navigates via keyboard', async () => {
    const api = createMockMePasteApi();
    render(<HistoryView api={api} searchDebounceMs={10} />);

    // Wait for initial history state
    const firstCard = await screen.findByTestId('clipboard-card-rec-text-1');
    expect(firstCard).toHaveAttribute('data-selected', 'true');
    expect(screen.getByText('Ctrl+1')).toBeInTheDocument();
    expect(screen.getByText('RTF')).toBeInTheDocument();
    expect(screen.getByText('Notepad')).toBeInTheDocument();

    // ArrowRight moves selection to second card
    fireEvent.keyDown(window, { key: 'ArrowRight' });
    await waitFor(() => {
      expect(screen.getByTestId('clipboard-card-rec-code-2')).toHaveAttribute(
        'data-selected',
        'true'
      );
    });

    // Shift+Enter selects current record as plain text
    fireEvent.keyDown(window, { key: 'Enter', shiftKey: true });
    await waitFor(() => {
      expect(api.getLastSelectCall()).toEqual({
        id: 'rec-code-2',
        asPlainText: true,
        copyOnly: false,
      });
    });

    // Ctrl+3 quick-pastes 3rd item in current list
    fireEvent.keyDown(window, { key: '3', code: 'Digit3', ctrlKey: true });
    await waitFor(() => {
      expect(api.getLastSelectCall()?.asPlainText).toBe(false);
    });
  });

  it('debounces search, switches scopes, and Esc clears search before hiding panel', async () => {
    const user = userEvent.setup();
    const api = createMockMePasteApi();
    render(<HistoryView api={api} searchDebounceMs={10} />);

    await screen.findByTestId('clipboard-card-rec-text-1');

    // Type in search input
    const searchInput = screen.getByLabelText('搜索剪贴板记录');
    await user.type(searchInput, 'github');

    await waitFor(() => {
      expect(screen.getByTestId('clipboard-card-rec-link-3')).toBeInTheDocument();
      expect(screen.queryByTestId('clipboard-card-rec-text-1')).not.toBeInTheDocument();
      expect(screen.getByTestId('search-result-count')).toHaveTextContent('1');
    });

    // First Esc clears search (does NOT hide panel)
    fireEvent.keyDown(window, { key: 'Escape' });
    await waitFor(() => {
      expect(searchInput).toHaveValue('');
      expect(screen.getByTestId('clipboard-card-rec-text-1')).toBeInTheDocument();
    });
    expect(api.wasHideCalled()).toBe(false);

    // Switch to favorites scope
    await user.click(screen.getByRole('tab', { name: /收藏/ }));
    await waitFor(() => {
      expect(screen.getByTestId('clipboard-card-rec-text-1')).toBeInTheDocument();
      expect(screen.getByTestId('clipboard-card-rec-link-3')).toBeInTheDocument();
      expect(screen.queryByTestId('clipboard-card-rec-code-2')).not.toBeInTheDocument();
    });

    // Second Esc hides panel when search and kind filter are clear
    fireEvent.keyDown(window, { key: 'Escape' });
    await waitFor(() => {
      expect(api.wasHideCalled()).toBe(true);
    });
  });

  it('opens context menu with plain-text disabled on image cards and supports copy-only & delete', async () => {
    const user = userEvent.setup();
    const api = createMockMePasteApi();
    render(<HistoryView api={api} searchDebounceMs={10} />);

    const imageCard = await screen.findByTestId('clipboard-card-rec-image-5');
    fireEvent.contextMenu(imageCard, { clientX: 120, clientY: 120 });

    const plainTextBtn = await screen.findByRole('menuitem', { name: '粘贴为纯文本' });
    expect(plainTextBtn).toBeDisabled();

    const copyOnlyBtn = screen.getByRole('menuitem', { name: '仅复制到剪贴板' });
    await user.click(copyOnlyBtn);
    await waitFor(() => {
      expect(api.getLastSelectCall()).toEqual({
        id: 'rec-image-5',
        asPlainText: false,
        copyOnly: true,
      });
    });

    // Shift+Ctrl+1 on image card (now promoted to #1) reports safe plain-text error
    fireEvent.keyDown(window, {
      key: '!',
      code: 'Digit1',
      ctrlKey: true,
      shiftKey: true,
    });
    expect(
      await screen.findByText('无法将此内容转换为纯文本，剪贴板未更改。')
    ).toBeInTheDocument();

    // Right-click delete removes the record
    fireEvent.contextMenu(screen.getByTestId('clipboard-card-rec-image-5'));
    await user.click(await screen.findByRole('menuitem', { name: '删除' }));
    await waitFor(() => {
      expect(screen.queryByTestId('clipboard-card-rec-image-5')).not.toBeInTheDocument();
    });
  });

  it('shows pause banner when capture is paused and releases DOM on panel-hidden', async () => {
    const user = userEvent.setup();
    const api = createMockMePasteApi({
      initialSettings: { isCapturePaused: true },
    });
    render(<HistoryView api={api} searchDebounceMs={10} />);

    expect(await screen.findByTestId('pause-banner')).toBeInTheDocument();

    // Resume from banner
    await user.click(screen.getByRole('button', { name: '恢复记录' }));
    await waitFor(() => {
      expect(screen.queryByTestId('pause-banner')).not.toBeInTheDocument();
    });

    // Panel hidden releases card strip DOM
    act(() => {
      api.emitPanelHidden();
    });
    await waitFor(() => {
      expect(screen.getByTestId('history-panel-hidden')).toBeInTheDocument();
      expect(screen.queryByTestId('card-strip')).not.toBeInTheDocument();
    });

    // Panel shown restores card strip DOM
    act(() => {
      api.emitPanelShown();
    });
    expect(await screen.findByTestId('card-strip')).toBeInTheDocument();
  });

  it('does not double-paste and honors Shift+Enter when a card body is focused', async () => {
    const api = createMockMePasteApi();
    render(<HistoryView api={api} searchDebounceMs={10} />);

    const card = await screen.findByTestId('clipboard-card-rec-code-2');
    const cardBody = card.querySelector('.clip-card__body') as HTMLElement;
    expect(cardBody).toBeTruthy();

    cardBody.focus();
    fireEvent.keyDown(cardBody, { key: 'Enter', shiftKey: false });
    await waitFor(() => {
      expect(api.getSelectCallHistory()).toEqual([
        { id: 'rec-code-2', asPlainText: false, copyOnly: false },
      ]);
    });

    fireEvent.keyDown(cardBody, { key: 'Enter', shiftKey: true });
    await waitFor(() => {
      expect(api.getSelectCallHistory()).toEqual([
        { id: 'rec-code-2', asPlainText: false, copyOnly: false },
        { id: 'rec-code-2', asPlainText: true, copyOnly: false },
      ]);
    });
  });

  it('preserves in-progress search input if history-updated fires during debounce window', async () => {
    const api = createMockMePasteApi();
    render(<HistoryView api={api} searchDebounceMs={120} />);

    await screen.findByTestId('clipboard-card-rec-text-1');
    const searchInput = screen.getByLabelText('搜索剪贴板记录');

    fireEvent.change(searchInput, { target: { value: 'github' } });
    expect(searchInput).toHaveValue('github');

    // Simulate a backend history-updated event arriving before the 120ms debounce fires
    act(() => {
      api.emitHistoryUpdated();
    });
    expect(searchInput).toHaveValue('github');

    // After debounce completes, filtered search results appear and input stays intact
    await waitFor(() => {
      expect(screen.getByTestId('clipboard-card-rec-link-3')).toBeInTheDocument();
      expect(screen.queryByTestId('clipboard-card-rec-text-1')).not.toBeInTheDocument();
    });
    expect(searchInput).toHaveValue('github');
  });
});
