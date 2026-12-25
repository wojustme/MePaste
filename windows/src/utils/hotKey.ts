import type { HotKeyDto } from '../types';

/**
 * Win32 RegisterHotKey modifier bitmask constants matching `mepaste-core`.
 */
export const MOD_ALT = 0x0001;
export const MOD_CONTROL = 0x0002;
export const MOD_SHIFT = 0x0004;
export const MOD_WIN = 0x0008;

export const DEFAULT_HOTKEY: HotKeyDto = {
  key: 'V',
  keyCode: 0x56,
  modifiers: MOD_CONTROL | MOD_SHIFT,
  displayName: 'Ctrl+Shift+V',
  isDefault: true,
};

export interface HotKeyCaptureInput {
  key: string;
  code: string;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
}

export type HotKeyCaptureResult =
  | { ok: true; keyCode: number; modifiers: number; key: string; displayName: string }
  | { ok: false; reason: string };

const MODIFIER_KEYS = new Set([
  'Control',
  'Shift',
  'Alt',
  'Meta',
  'OS',
  'AltGraph',
]);

/**
 * Maps browser KeyboardEvent.code to Win32 Virtual-Key (VK_*) code & display name.
 */
const CODE_TO_VK: Record<string, { vk: number; label: string }> = {
  // Letters A-Z (0x41..0x5A)
  ...Object.fromEntries(
    Array.from({ length: 26 }, (_, i) => {
      const ch = String.fromCharCode(65 + i);
      return [`Key${ch}`, { vk: 0x41 + i, label: ch }];
    })
  ),
  // Digits 0-9 (0x30..0x39)
  ...Object.fromEntries(
    Array.from({ length: 10 }, (_, i) => [`Digit${i}`, { vk: 0x30 + i, label: String(i) }])
  ),
  // Function keys F1-F12 (0x70..0x7B)
  ...Object.fromEntries(
    Array.from({ length: 12 }, (_, i) => [`F${i + 1}`, { vk: 0x70 + i, label: `F${i + 1}` }])
  ),
  Space: { vk: 0x20, label: 'Space' },
  Enter: { vk: 0x0d, label: 'Enter' },
  Tab: { vk: 0x09, label: 'Tab' },
  Backspace: { vk: 0x08, label: 'Backspace' },
  Delete: { vk: 0x2e, label: 'Delete' },
  Insert: { vk: 0x2d, label: 'Insert' },
  Home: { vk: 0x24, label: 'Home' },
  End: { vk: 0x23, label: 'End' },
  PageUp: { vk: 0x21, label: 'PageUp' },
  PageDown: { vk: 0x22, label: 'PageDown' },
  ArrowUp: { vk: 0x26, label: 'Up' },
  ArrowDown: { vk: 0x28, label: 'Down' },
  ArrowLeft: { vk: 0x25, label: 'Left' },
  ArrowRight: { vk: 0x27, label: 'Right' },
  Backquote: { vk: 0xc0, label: '`' },
  Minus: { vk: 0xbd, label: '-' },
  Equal: { vk: 0xbb, label: '=' },
  BracketLeft: { vk: 0xdb, label: '[' },
  BracketRight: { vk: 0xdd, label: ']' },
  Backslash: { vk: 0xdc, label: '\\' },
  Semicolon: { vk: 0xba, label: ';' },
  Quote: { vk: 0xde, label: "'" },
  Comma: { vk: 0xbc, label: ',' },
  Period: { vk: 0xbe, label: '.' },
  Slash: { vk: 0xbf, label: '/' },
};

export function formatHotKeyDisplay(modifiers: number, keyLabel: string): string {
  const parts: string[] = [];
  if (modifiers & MOD_CONTROL) parts.push('Ctrl');
  if (modifiers & MOD_ALT) parts.push('Alt');
  if (modifiers & MOD_SHIFT) parts.push('Shift');
  if (modifiers & MOD_WIN) parts.push('Win');
  parts.push(keyLabel);
  return parts.join('+');
}

export function isDefaultHotKey(keyCode: number, modifiers: number): boolean {
  return keyCode === DEFAULT_HOTKEY.keyCode && modifiers === DEFAULT_HOTKEY.modifiers;
}

export function parseHotKeyFromEvent(event: HotKeyCaptureInput): HotKeyCaptureResult {
  if (MODIFIER_KEYS.has(event.key)) {
    return { ok: false, reason: '请配合一个主键（如 V、Space、F1）完成录制。' };
  }

  let modifiers = 0;
  if (event.ctrlKey) modifiers |= MOD_CONTROL;
  if (event.altKey) modifiers |= MOD_ALT;
  if (event.shiftKey) modifiers |= MOD_SHIFT;
  if (event.metaKey) modifiers |= MOD_WIN;

  if (modifiers === 0) {
    return { ok: false, reason: '全局快捷键至少需要包含 Ctrl、Alt、Shift 或 Win 修饰键。' };
  }

  // Disallow Shift-only with printable letters/digits to avoid breaking normal typing
  if (modifiers === MOD_SHIFT && (/^Key[A-Z]$/.test(event.code) || /^Digit[0-9]$/.test(event.code))) {
    return { ok: false, reason: '请勿仅使用 Shift + 字母/数字，请加上 Ctrl、Alt 或 Win。' };
  }

  const mapped = CODE_TO_VK[event.code];
  if (!mapped) {
    return { ok: false, reason: `不支持的按键（${event.key || event.code}），请尝试其他组合。` };
  }

  return {
    ok: true,
    keyCode: mapped.vk,
    modifiers,
    key: mapped.label,
    displayName: formatHotKeyDisplay(modifiers, mapped.label),
  };
}
