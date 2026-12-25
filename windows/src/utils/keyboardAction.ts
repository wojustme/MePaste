/**
 * Keyboard action resolution for the Windows History Panel.
 * Mirrors macOS `HistoryKeyboardAction.swift`, adapted to Windows conventions:
 * - ArrowLeft / ArrowRight: move selection
 * - Enter: paste/copy selected record
 * - Shift+Enter: paste/copy selected record as plain text
 * - Ctrl+1..Ctrl+9: quick use top 9 items in current list
 * - Shift+Ctrl+1..Shift+Ctrl+9: quick use top 9 items as plain text
 * - Escape: clear search/filter first, then hide panel
 */

export type HistoryKeyboardAction =
  | { type: 'moveSelection'; delta: number }
  | { type: 'useSelection'; asPlainText: boolean }
  | { type: 'quickPaste'; number: number; asPlainText: boolean }
  | { type: 'escape' };

export interface KeyboardEventLike {
  key: string;
  code?: string;
  ctrlKey: boolean;
  shiftKey: boolean;
  altKey: boolean;
  metaKey: boolean;
  isComposing?: boolean;
  keyCode?: number;
}

const DIGIT_CODE_TO_NUMBER: Record<string, number> = {
  Digit1: 1,
  Digit2: 2,
  Digit3: 3,
  Digit4: 4,
  Digit5: 5,
  Digit6: 6,
  Digit7: 7,
  Digit8: 8,
  Digit9: 9,
  Numpad1: 1,
  Numpad2: 2,
  Numpad3: 3,
  Numpad4: 4,
  Numpad5: 5,
  Numpad6: 6,
  Numpad7: 7,
  Numpad8: 8,
  Numpad9: 9,
};

const SHIFTED_SYMBOL_TO_NUMBER: Record<string, number> = {
  '!': 1,
  '@': 2,
  '#': 3,
  '$': 4,
  '%': 5,
  '^': 6,
  '&': 7,
  '*': 8,
  '(': 9,
};

function resolveDigitNumber(event: KeyboardEventLike): number | null {
  if (event.code && event.code in DIGIT_CODE_TO_NUMBER) {
    return DIGIT_CODE_TO_NUMBER[event.code];
  }
  if (/^[1-9]$/.test(event.key)) {
    return Number(event.key);
  }
  if (event.shiftKey && event.key in SHIFTED_SYMBOL_TO_NUMBER) {
    return SHIFTED_SYMBOL_TO_NUMBER[event.key];
  }
  return null;
}

export function resolveHistoryKeyboardAction(
  event: KeyboardEventLike
): HistoryKeyboardAction | null {
  // Ignore IME composition keystrokes (including keyCode 229 used by WebView2/Chromium)
  if (event.isComposing || event.key === 'Process' || event.keyCode === 229) {
    return null;
  }

  const hasCtrl = event.ctrlKey;
  const hasShift = event.shiftKey;
  const hasAlt = event.altKey;
  const hasMeta = event.metaKey;

  // Quick paste: Ctrl+1..9 or Shift+Ctrl+1..9
  if (hasCtrl && !hasAlt && !hasMeta) {
    const num = resolveDigitNumber(event);
    if (num !== null) {
      return { type: 'quickPaste', number: num, asPlainText: hasShift };
    }
  }

  // Navigation arrows (unmodified)
  if (!hasCtrl && !hasShift && !hasAlt && !hasMeta) {
    if (event.key === 'ArrowLeft') {
      return { type: 'moveSelection', delta: -1 };
    }
    if (event.key === 'ArrowRight') {
      return { type: 'moveSelection', delta: 1 };
    }
    if (event.key === 'Escape') {
      return { type: 'escape' };
    }
  }

  // Enter / Shift+Enter
  if (event.key === 'Enter' && !hasCtrl && !hasAlt && !hasMeta) {
    return { type: 'useSelection', asPlainText: hasShift };
  }

  return null;
}

/**
 * Returns true if a keydown event represents printable character input that should
 * naturally focus the search box when pressed outside an input.
 */
export function isPrintableSearchTrigger(event: KeyboardEventLike): boolean {
  if (event.isComposing || event.key === 'Process' || event.keyCode === 229) {
    return false;
  }
  if (event.ctrlKey || event.altKey || event.metaKey) {
    return false;
  }
  return event.key.length === 1 && event.key !== ' ';
}
