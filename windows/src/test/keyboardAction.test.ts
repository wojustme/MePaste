import { describe, expect, it } from 'vitest';
import {
  isPrintableSearchTrigger,
  resolveHistoryKeyboardAction,
} from '../utils/keyboardAction';
import {
  MOD_ALT,
  MOD_CONTROL,
  MOD_SHIFT,
  MOD_WIN,
  parseHotKeyFromEvent,
} from '../utils/hotKey';
import { formatRelativeTime } from '../utils/relativeTime';
import { normalizeExecutableIdentifier } from '../utils/visualCategory';

const baseEvent = {
  key: '',
  code: '',
  ctrlKey: false,
  shiftKey: false,
  altKey: false,
  metaKey: false,
  isComposing: false,
};

describe('resolveHistoryKeyboardAction', () => {
  it('resolves ArrowLeft and ArrowRight to selection movement', () => {
    expect(resolveHistoryKeyboardAction({ ...baseEvent, key: 'ArrowLeft' })).toEqual({
      type: 'moveSelection',
      delta: -1,
    });
    expect(resolveHistoryKeyboardAction({ ...baseEvent, key: 'ArrowRight' })).toEqual({
      type: 'moveSelection',
      delta: 1,
    });
    // Modified arrows should not move selection
    expect(
      resolveHistoryKeyboardAction({ ...baseEvent, key: 'ArrowRight', ctrlKey: true })
    ).toBeNull();
  });

  it('resolves Enter and Shift+Enter to useSelection', () => {
    expect(resolveHistoryKeyboardAction({ ...baseEvent, key: 'Enter' })).toEqual({
      type: 'useSelection',
      asPlainText: false,
    });
    expect(
      resolveHistoryKeyboardAction({ ...baseEvent, key: 'Enter', shiftKey: true })
    ).toEqual({
      type: 'useSelection',
      asPlainText: true,
    });
  });

  it('resolves Ctrl+1..9 and Shift+Ctrl+1..9 including Numpad and shifted symbols', () => {
    expect(
      resolveHistoryKeyboardAction({
        ...baseEvent,
        key: '1',
        code: 'Digit1',
        ctrlKey: true,
      })
    ).toEqual({ type: 'quickPaste', number: 1, asPlainText: false });

    expect(
      resolveHistoryKeyboardAction({
        ...baseEvent,
        key: '9',
        code: 'Numpad9',
        ctrlKey: true,
      })
    ).toEqual({ type: 'quickPaste', number: 9, asPlainText: false });

    expect(
      resolveHistoryKeyboardAction({
        ...baseEvent,
        key: '@',
        code: 'Digit2',
        ctrlKey: true,
        shiftKey: true,
      })
    ).toEqual({ type: 'quickPaste', number: 2, asPlainText: true });

    expect(
      resolveHistoryKeyboardAction({
        ...baseEvent,
        key: '#',
        ctrlKey: true,
        shiftKey: true,
      })
    ).toEqual({ type: 'quickPaste', number: 3, asPlainText: true });

    // Ctrl+Alt+1 is ignored
    expect(
      resolveHistoryKeyboardAction({
        ...baseEvent,
        key: '1',
        code: 'Digit1',
        ctrlKey: true,
        altKey: true,
      })
    ).toBeNull();
  });

  it('resolves Escape and ignores IME composition events', () => {
    expect(resolveHistoryKeyboardAction({ ...baseEvent, key: 'Escape' })).toEqual({
      type: 'escape',
    });
    expect(
      resolveHistoryKeyboardAction({ ...baseEvent, key: 'Enter', isComposing: true })
    ).toBeNull();
    expect(
      resolveHistoryKeyboardAction({ ...baseEvent, key: 'Process', keyCode: 229 })
    ).toBeNull();
  });

  it('identifies printable search trigger keys', () => {
    expect(isPrintableSearchTrigger({ ...baseEvent, key: 'a' })).toBe(true);
    expect(isPrintableSearchTrigger({ ...baseEvent, key: '中' })).toBe(true);
    expect(isPrintableSearchTrigger({ ...baseEvent, key: ' ' })).toBe(false);
    expect(isPrintableSearchTrigger({ ...baseEvent, key: 'a', ctrlKey: true })).toBe(false);
    expect(isPrintableSearchTrigger({ ...baseEvent, key: 'Enter' })).toBe(false);
  });
});

describe('parseHotKeyFromEvent', () => {
  it('parses valid Windows modifier combinations', () => {
    const res = parseHotKeyFromEvent({
      key: 'V',
      code: 'KeyV',
      ctrlKey: true,
      altKey: false,
      shiftKey: true,
      metaKey: false,
    });
    expect(res).toEqual({
      ok: true,
      keyCode: 0x56,
      modifiers: MOD_CONTROL | MOD_SHIFT,
      key: 'V',
      displayName: 'Ctrl+Shift+V',
    });

    const winRes = parseHotKeyFromEvent({
      key: 'F2',
      code: 'F2',
      ctrlKey: false,
      altKey: true,
      shiftKey: false,
      metaKey: true,
    });
    expect(winRes).toEqual({
      ok: true,
      keyCode: 0x71,
      modifiers: MOD_ALT | MOD_WIN,
      key: 'F2',
      displayName: 'Alt+Win+F2',
    });
  });

  it('rejects modifier-only, unmodified, or Shift-only letter keys', () => {
    expect(
      parseHotKeyFromEvent({
        key: 'Control',
        code: 'ControlLeft',
        ctrlKey: true,
        altKey: false,
        shiftKey: false,
        metaKey: false,
      }).ok
    ).toBe(false);

    expect(
      parseHotKeyFromEvent({
        key: 'v',
        code: 'KeyV',
        ctrlKey: false,
        altKey: false,
        shiftKey: false,
        metaKey: false,
      }).ok
    ).toBe(false);

    expect(
      parseHotKeyFromEvent({
        key: 'V',
        code: 'KeyV',
        ctrlKey: false,
        altKey: false,
        shiftKey: true,
        metaKey: false,
      }).ok
    ).toBe(false);
  });
});

describe('utility helpers', () => {
  it('formats Chinese relative timestamps accurately', () => {
    const now = new Date('2026-05-10T12:00:00Z');
    expect(formatRelativeTime(new Date(now.getTime() - 10_000), now)).toBe('刚刚');
    expect(formatRelativeTime(new Date(now.getTime() - 5 * 60_000), now)).toBe('5 分钟前');
    expect(formatRelativeTime(new Date(now.getTime() - 3 * 3600_000), now)).toBe('3 小时前');
    expect(formatRelativeTime(new Date(now.getTime() - 4 * 86_400_000), now)).toBe('4 天前');
  });

  it('normalizes Windows executable names and paths', () => {
    expect(normalizeExecutableIdentifier('1Password')).toEqual({
      identifier: '1password.exe',
      name: '1Password',
    });
    expect(
      normalizeExecutableIdentifier('C:\\Program Files\\KeePassXC\\KeePassXC.exe')
    ).toEqual({
      identifier: 'keepassxc.exe',
      name: 'KeePassXC',
    });
    expect(normalizeExecutableIdentifier('   ')).toBeNull();
    expect(normalizeExecutableIdentifier('bad<name>.exe')).toBeNull();
  });
});
