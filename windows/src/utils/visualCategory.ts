import type { ClipboardColorDto, ClipboardRecordDto } from '../types';

export type VisualCategoryKind = 'text' | 'code' | 'link' | 'color' | 'image' | 'files' | 'other';

export interface VisualCategory {
  type: VisualCategoryKind;
  label: string;
  accentHex: string;
  accentBg: string;
  accentBorder: string;
  colorValue?: ClipboardColorDto;
}

function rgba(r: number, g: number, b: number, a: number): string {
  return `rgba(${r}, ${g}, ${b}, ${a})`;
}

export function resolveVisualCategory(record: ClipboardRecordDto): VisualCategory {
  if (record.kind === 'image') {
    return {
      type: 'image',
      label: '图片',
      accentHex: '#ad5ced',
      accentBg: rgba(173, 92, 237, 0.13),
      accentBorder: rgba(173, 92, 237, 0.24),
    };
  }
  if (record.kind === 'files') {
    return {
      type: 'files',
      label: '文件',
      accentHex: '#eb8a24',
      accentBg: rgba(235, 138, 36, 0.13),
      accentBorder: rgba(235, 138, 36, 0.24),
    };
  }
  if (record.kind === 'other') {
    return {
      type: 'other',
      label: '剪贴板',
      accentHex: '#788799',
      accentBg: rgba(120, 135, 153, 0.13),
      accentBorder: rgba(120, 135, 153, 0.24),
    };
  }

  // kind === 'text'
  if (record.detectedColor) {
    const c = record.detectedColor;
    const r = Math.round(c.red * 255);
    const g = Math.round(c.green * 255);
    const b = Math.round(c.blue * 255);
    return {
      type: 'color',
      label: '颜色',
      accentHex: rgba(r, g, b, Math.max(c.alpha, 0.85)),
      accentBg: rgba(r, g, b, 0.14),
      accentBorder: rgba(r, g, b, 0.26),
      colorValue: c,
    };
  }
  if (record.detectedUrl) {
    return {
      type: 'link',
      label: '链接',
      accentHex: '#0fa6bf',
      accentBg: rgba(15, 166, 191, 0.13),
      accentBorder: rgba(15, 166, 191, 0.24),
    };
  }
  if (record.isCodeLike) {
    return {
      type: 'code',
      label: '代码',
      accentHex: '#6366f1',
      accentBg: rgba(99, 102, 241, 0.13),
      accentBorder: rgba(99, 102, 241, 0.24),
    };
  }
  return {
    type: 'text',
    label: '文本',
    accentHex: '#3b82f5',
    accentBg: rgba(59, 130, 245, 0.13),
    accentBorder: rgba(59, 130, 245, 0.24),
  };
}

export function extractUrlHost(rawUrl: string | null): string | null {
  if (!rawUrl) return null;
  try {
    return new URL(rawUrl).host || null;
  } catch {
    return null;
  }
}

export type FileIconKind = 'image' | 'pdf' | 'archive' | 'code' | 'video' | 'audio' | 'folder' | 'doc';

export function resolveFileIconKind(fileName: string): FileIconKind {
  const dotIdx = fileName.lastIndexOf('.');
  if (dotIdx <= 0 || dotIdx === fileName.length - 1) {
    return 'folder';
  }
  const ext = fileName.slice(dotIdx + 1).toLowerCase();
  if (['png', 'jpg', 'jpeg', 'gif', 'webp', 'bmp', 'ico', 'heic', 'svg'].includes(ext)) return 'image';
  if (ext === 'pdf') return 'pdf';
  if (['zip', 'tar', 'gz', '7z', 'rar', 'dmg', 'pkg', 'msi'].includes(ext)) return 'archive';
  if (['swift', 'ts', 'tsx', 'js', 'jsx', 'py', 'go', 'rs', 'json', 'md', 'html', 'css', 'toml', 'yaml', 'yml', 'ps1'].includes(ext)) {
    return 'code';
  }
  if (['mp4', 'mov', 'mkv', 'avi', 'webm'].includes(ext)) return 'video';
  if (['mp3', 'wav', 'm4a', 'flac', 'ogg'].includes(ext)) return 'audio';
  return 'doc';
}

export function normalizeExecutableIdentifier(input: string): { identifier: string; name: string } | null {
  const trimmed = input.trim();
  if (!trimmed) return null;

  // Allow pasting a full Windows path like C:\Program Files\1Password\1Password.exe
  const segments = trimmed.split(/[\\/]/).filter(Boolean);
  const lastSegment = segments[segments.length - 1] ?? trimmed;
  if (!lastSegment) return null;

  const hasExe = lastSegment.toLowerCase().endsWith('.exe');
  const identifier = (hasExe ? lastSegment : `${lastSegment}.exe`).toLowerCase();
  const baseName = lastSegment.replace(/\.exe$/i, '');
  if (!baseName || /[\s<>:"|?*]/.test(identifier)) {
    return null;
  }
  return { identifier, name: baseName };
}
