import React, { useEffect, useState } from 'react';
import {
  AlignLeft,
  Archive,
  Clipboard,
  Code2,
  Copy,
  File,
  FileAudio,
  FileCode2,
  FileImage,
  FileText,
  FileVideo,
  Folder,
  Globe,
  Image as ImageIcon,
  Link2,
  Palette,
  Star,
  Trash2,
} from 'lucide-react';
import type { ClipboardRecordDto } from '../types';
import { formatAbsoluteTime, formatRelativeTime } from '../utils/relativeTime';
import {
  extractUrlHost,
  resolveFileIconKind,
  resolveVisualCategory,
  type FileIconKind,
  type VisualCategory,
} from '../utils/visualCategory';
import { KeyCapBadge } from './DesignComponents';

export interface ClipboardCardProps {
  record: ClipboardRecordDto;
  isSelected: boolean;
  canPasteDirectly: boolean;
  referenceDate: Date;
  thumbnailUrl?: string | null;
  onRequestThumbnail: (id: string) => Promise<string | null>;
  onSelect: () => void;
  onPlainText: () => void;
  onCopyOnly: () => void;
  onToggleFavorite: () => void;
  onDelete: () => void;
  onContextMenu: (e: React.MouseEvent) => void;
  cardRef?: (el: HTMLElement | null) => void;
}

function renderCategoryIcon(category: VisualCategory) {
  const props = { size: 12.5, strokeWidth: 2.2, style: { color: category.accentHex } };
  switch (category.type) {
    case 'text':
      return <AlignLeft {...props} />;
    case 'code':
      return <Code2 {...props} />;
    case 'link':
      return <Link2 {...props} />;
    case 'color':
      return <Palette {...props} />;
    case 'image':
      return <ImageIcon {...props} />;
    case 'files':
      return <Folder {...props} />;
    case 'other':
      return <Clipboard {...props} />;
  }
}

function renderFileIcon(kind: FileIconKind, color: string) {
  const props = { size: 13, strokeWidth: 2, style: { color } };
  switch (kind) {
    case 'image':
      return <FileImage {...props} />;
    case 'pdf':
      return <FileText {...props} />;
    case 'archive':
      return <Archive {...props} />;
    case 'code':
      return <FileCode2 {...props} />;
    case 'video':
      return <FileVideo {...props} />;
    case 'audio':
      return <FileAudio {...props} />;
    case 'folder':
      return <Folder {...props} />;
    case 'doc':
      return <File {...props} />;
  }
}

export const ClipboardCard: React.FC<ClipboardCardProps> = React.memo(
  ({
    record,
    isSelected,
    canPasteDirectly,
    referenceDate,
    thumbnailUrl,
    onRequestThumbnail,
    onSelect,
    onPlainText,
    onCopyOnly,
    onToggleFavorite,
    onDelete,
    onContextMenu,
    cardRef,
  }) => {
    const category = resolveVisualCategory(record);
    const [loadedThumb, setLoadedThumb] = useState<string | null>(thumbnailUrl ?? null);
    const [thumbFailed, setThumbFailed] = useState(false);

    useEffect(() => {
      if (thumbnailUrl !== undefined) {
        setLoadedThumb(thumbnailUrl);
        return;
      }
      if (!record.hasImage) {
        setLoadedThumb(null);
        return;
      }
      let cancelled = false;
      onRequestThumbnail(record.id)
        .then((url) => {
          if (!cancelled) {
            setLoadedThumb(url);
            setThumbFailed(!url);
          }
        })
        .catch(() => {
          if (!cancelled) setThumbFailed(true);
        });
      return () => {
        cancelled = true;
      };
    }, [record.id, record.hasImage, thumbnailUrl, onRequestThumbnail]);

    const renderPreview = () => {
      if (category.type === 'color' && category.colorValue) {
        const c = category.colorValue;
        const r = Math.round(c.red * 255);
        const g = Math.round(c.green * 255);
        const b = Math.round(c.blue * 255);
        return (
          <div className="preview-color">
            <div
              className="preview-color__swatch"
              style={{
                backgroundColor: `rgba(${r}, ${g}, ${b}, ${c.alpha})`,
              }}
            />
            <div className="preview-color__meta">
              <span className="preview-color__hex">{c.hex}</span>
              <span className="preview-color__rgb">
                RGB {r}, {g}, {b}
              </span>
            </div>
          </div>
        );
      }

      if (category.type === 'image') {
        return (
          <div className="preview-image">
            {loadedThumb ? (
              <img
                src={loadedThumb}
                alt={record.title}
                className="preview-image__img"
                draggable={false}
              />
            ) : thumbFailed ? (
              <div className="preview-image__loading">
                <ImageIcon size={22} />
                <span>图片预览不可用</span>
              </div>
            ) : (
              <div className="preview-image__loading">
                <span className="spinner" aria-hidden="true" />
                <span>加载缩略图…</span>
              </div>
            )}
          </div>
        );
      }

      if (category.type === 'link') {
        const host = extractUrlHost(record.detectedUrl);
        return (
          <div className="preview-link">
            {host && (
              <div
                className="preview-link__host"
                style={{
                  backgroundColor: category.accentBg,
                  color: category.accentHex,
                }}
              >
                <Globe size={12.5} />
                <span>{host}</span>
              </div>
            )}
            <p className="preview-link__url">{record.cardPreviewText ?? record.title}</p>
          </div>
        );
      }

      if (category.type === 'files') {
        const visibleFiles = record.fileNames.slice(0, 3);
        const remaining = record.fileNames.length - visibleFiles.length;
        return (
          <div className="preview-files">
            {visibleFiles.map((fileName, idx) => (
              <div key={`${fileName}-${idx}`} className="preview-files__row">
                <span
                  className="preview-files__icon"
                  style={{ backgroundColor: category.accentBg }}
                >
                  {renderFileIcon(resolveFileIconKind(fileName), category.accentHex)}
                </span>
                <span className="preview-files__name" title={fileName}>
                  {fileName}
                </span>
              </div>
            ))}
            {remaining > 0 && (
              <span className="preview-files__more">还有 {remaining} 个文件…</span>
            )}
          </div>
        );
      }

      if (category.type === 'code' || category.type === 'text') {
        return (
          <>
            <p
              className={`preview-text${
                category.type === 'code' ? ' preview-text--code' : ''
              }${record.isPreviewTruncated ? ' preview-text--truncated' : ''}`}
            >
              {record.cardPreviewText ?? record.title}
            </p>
            {record.isPreviewTruncated && (
              <span className="preview-truncated-pill">已节选预览 · 粘贴时保留全文</span>
            )}
          </>
        );
      }

      return (
        <div className="preview-other">
          <Clipboard size={28} strokeWidth={1.5} />
          <span className="preview-other__title">{record.title}</span>
        </div>
      );
    };

    const relativeTime = formatRelativeTime(new Date(record.createdAtMs), referenceDate);
    const fullTime = formatAbsoluteTime(new Date(record.createdAtMs));

    return (
      <article
        ref={cardRef}
        data-testid={`clipboard-card-${record.id}`}
        data-selected={isSelected ? 'true' : 'false'}
        className={`clip-card${isSelected ? ' clip-card--selected' : ''}`}
        onContextMenu={onContextMenu}
      >
        {/* Header sits outside paste hit target so starring never pastes */}
        <div
          className="clip-card__header"
          style={{
            backgroundColor: category.accentBg,
            borderBottomColor: category.accentBorder,
          }}
        >
          <span className="clip-card__category">
            {renderCategoryIcon(category)}
            <span>{category.label}</span>
            {record.hasRtf && (
              <span className="clip-card__rtf-tag" title="包含富文本 (RTF) 格式">
                RTF
              </span>
            )}
          </span>

          <span className="clip-card__header-spacer" />

          {record.quickPasteNumber !== null && (
            <KeyCapBadge
              text={`Ctrl+${record.quickPasteNumber}`}
              prominent={isSelected}
              title={`按 Ctrl+${record.quickPasteNumber} 使用此项，按 Shift+Ctrl+${record.quickPasteNumber} 使用纯文本`}
            />
          )}

          <button
            type="button"
            className={`clip-card__star-btn${
              record.isFavorite ? ' clip-card__star-btn--active' : ''
            }`}
            title={
              record.isFavorite
                ? '取消收藏后将重新受历史容量限制'
                : '收藏并永久保留'
            }
            aria-label={record.isFavorite ? '取消收藏' : '收藏并永久保留'}
            aria-pressed={record.isFavorite}
            onClick={(e) => {
              e.stopPropagation();
              onToggleFavorite();
            }}
          >
            <Star size={13} fill={record.isFavorite ? 'currentColor' : 'none'} />
          </button>
        </div>

        {/* Clickable preview body */}
        <div
          role="button"
          tabIndex={0}
          className="clip-card__body"
          aria-label={`使用记录：${record.title}`}
          onClick={onSelect}
          onKeyDown={(e) => {
            if (e.nativeEvent.isComposing || e.ctrlKey || e.altKey || e.metaKey) {
              return;
            }
            if (e.key === 'Enter') {
              e.preventDefault();
              e.stopPropagation();
              if (e.shiftKey) {
                onPlainText();
              } else {
                onSelect();
              }
            } else if (e.key === ' ' && !e.shiftKey) {
              e.preventDefault();
              e.stopPropagation();
              onSelect();
            }
          }}
        >
          <div className="clip-card__preview">{renderPreview()}</div>

          <div className="clip-card__footer">
            <span className="clip-card__subtitle" title={record.subtitle}>
              {record.subtitle}
            </span>
            {record.sourceAppName && (
              <span
                className="clip-card__source-app"
                title={`来源应用：${record.sourceAppName}`}
              >
                {record.sourceAppName}
              </span>
            )}
            <span className="clip-card__time" title={fullTime}>
              {relativeTime}
            </span>
          </div>
        </div>

        {/* Hover quick action strip */}
        <div className="hover-action-strip" onClick={(e) => e.stopPropagation()}>
          {record.canPastePlainText && (
            <button
              type="button"
              className="hover-action-btn"
              title={
                canPasteDirectly
                  ? '粘贴为纯文本 (Shift+Enter)'
                  : '复制为纯文本 (Shift+Enter)'
              }
              aria-label={canPasteDirectly ? '粘贴为纯文本' : '复制为纯文本'}
              onClick={onPlainText}
            >
              <FileText size={11.5} />
            </button>
          )}
          <button
            type="button"
            className="hover-action-btn"
            title="仅复制到剪贴板"
            aria-label="仅复制到剪贴板"
            onClick={onCopyOnly}
          >
            <Copy size={11.5} />
          </button>
          <button
            type="button"
            className="hover-action-btn hover-action-btn--danger"
            title="删除此记录"
            aria-label="删除此记录"
            onClick={onDelete}
          >
            <Trash2 size={11.5} />
          </button>
        </div>
      </article>
    );
  }
);
