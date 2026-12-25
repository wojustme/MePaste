import React, { useEffect, useLayoutEffect, useRef, useState } from 'react';
import {
  ClipboardPaste,
  Copy,
  FileText,
  Star,
  Trash2,
} from 'lucide-react';
import type { ClipboardRecordDto } from '../types';

export interface ContextMenuState {
  record: ClipboardRecordDto;
  x: number;
  y: number;
}

export interface ContextMenuProps {
  state: ContextMenuState | null;
  canPasteDirectly: boolean;
  onClose: () => void;
  onSelect: (record: ClipboardRecordDto) => void;
  onPlainText: (record: ClipboardRecordDto) => void;
  onCopyOnly: (record: ClipboardRecordDto) => void;
  onToggleFavorite: (record: ClipboardRecordDto) => void;
  onDelete: (record: ClipboardRecordDto) => void;
}

export const ContextMenu: React.FC<ContextMenuProps> = ({
  state,
  canPasteDirectly,
  onClose,
  onSelect,
  onPlainText,
  onCopyOnly,
  onToggleFavorite,
  onDelete,
}) => {
  const menuRef = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState<{ left: number; top: number }>({ left: 0, top: 0 });

  useLayoutEffect(() => {
    if (!state) return;
    const el = menuRef.current;
    const width = el?.offsetWidth || 190;
    const height = el?.offsetHeight || 200;
    const maxLeft = Math.max(8, window.innerWidth - width - 8);
    const maxTop = Math.max(8, window.innerHeight - height - 8);
    setPos({
      left: Math.min(Math.max(8, state.x), maxLeft),
      top: Math.min(Math.max(8, state.y), maxTop),
    });
  }, [state]);

  useEffect(() => {
    if (!state) return;
    const handlePointerDown = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        onClose();
      }
    };
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.stopPropagation();
        onClose();
      }
    };
    window.addEventListener('mousedown', handlePointerDown);
    window.addEventListener('keydown', handleKeyDown, true);
    window.addEventListener('blur', onClose);
    return () => {
      window.removeEventListener('mousedown', handlePointerDown);
      window.removeEventListener('keydown', handleKeyDown, true);
      window.removeEventListener('blur', onClose);
    };
  }, [state, onClose]);

  if (!state) return null;

  const { record } = state;

  return (
    <div
      ref={menuRef}
      role="menu"
      aria-label="剪贴板记录操作菜单"
      className="context-menu"
      style={{ left: `${pos.left}px`, top: `${pos.top}px` }}
      onContextMenu={(e) => e.preventDefault()}
    >
      <button
        type="button"
        role="menuitem"
        className="context-menu__item"
        onClick={() => {
          onClose();
          onSelect(record);
        }}
      >
        <ClipboardPaste size={13.5} />
        <span>{canPasteDirectly ? '粘贴到原应用' : '复制到剪贴板'}</span>
      </button>

      <button
        type="button"
        role="menuitem"
        className="context-menu__item"
        disabled={!record.canPastePlainText}
        onClick={() => {
          onClose();
          onPlainText(record);
        }}
      >
        <FileText size={13.5} />
        <span>{canPasteDirectly ? '粘贴为纯文本' : '复制为纯文本'}</span>
      </button>

      {canPasteDirectly && (
        <button
          type="button"
          role="menuitem"
          className="context-menu__item"
          onClick={() => {
            onClose();
            onCopyOnly(record);
          }}
        >
          <Copy size={13.5} />
          <span>仅复制到剪贴板</span>
        </button>
      )}

      <div className="context-menu__divider" role="separator" />

      <button
        type="button"
        role="menuitem"
        className="context-menu__item"
        onClick={() => {
          onClose();
          onToggleFavorite(record);
        }}
      >
        <Star size={13.5} fill={record.isFavorite ? 'currentColor' : 'none'} />
        <span>{record.isFavorite ? '取消收藏' : '收藏并永久保留'}</span>
      </button>

      <div className="context-menu__divider" role="separator" />

      <button
        type="button"
        role="menuitem"
        className="context-menu__item context-menu__item--danger"
        onClick={() => {
          onClose();
          onDelete(record);
        }}
      >
        <Trash2 size={13.5} />
        <span>删除</span>
      </button>
    </div>
  );
};
