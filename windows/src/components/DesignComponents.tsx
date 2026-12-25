import React from 'react';
import { ClipboardList } from 'lucide-react';

export interface KeyCapBadgeProps {
  text: string;
  prominent?: boolean;
  title?: string;
}

export const KeyCapBadge: React.FC<KeyCapBadgeProps> = ({
  text,
  prominent = false,
  title,
}) => (
  <span
    className={`keycap-badge${prominent ? ' keycap-badge--prominent' : ''}`}
    title={title}
  >
    {text}
  </span>
);

export type StatusPillTint = 'green' | 'orange' | 'red' | 'secondary';

export interface StatusPillProps {
  title: string;
  tint: StatusPillTint;
  icon?: React.ReactNode;
}

export const StatusPill: React.FC<StatusPillProps> = ({ title, tint, icon }) => (
  <span className={`status-pill status-pill--${tint}`}>
    {icon ? icon : <span className="status-pill__dot" aria-hidden="true" />}
    <span>{title}</span>
  </span>
);

export const BrandIcon: React.FC<{ size?: 'sm' | 'lg' }> = ({ size = 'sm' }) => (
  <span className={`brand-icon brand-icon--${size}`} aria-hidden="true">
    <ClipboardList size={size === 'lg' ? 18 : 14} strokeWidth={2.2} />
  </span>
);

export interface ToggleSwitchProps {
  checked: boolean;
  onChange: (checked: boolean) => void;
  ariaLabel: string;
  disabled?: boolean;
}

export const ToggleSwitch: React.FC<ToggleSwitchProps> = ({
  checked,
  onChange,
  ariaLabel,
  disabled = false,
}) => (
  <button
    type="button"
    role="switch"
    aria-checked={checked}
    aria-label={ariaLabel}
    disabled={disabled}
    className={`toggle-switch${checked ? ' toggle-switch--checked' : ''}`}
    onClick={() => onChange(!checked)}
  >
    <span className="toggle-switch__thumb" />
  </button>
);

export interface ConfirmDialogProps {
  open: boolean;
  title: string;
  message: string;
  confirmLabel: string;
  cancelLabel?: string;
  danger?: boolean;
  onConfirm: () => void;
  onCancel: () => void;
}

export const ConfirmDialog: React.FC<ConfirmDialogProps> = ({
  open,
  title,
  message,
  confirmLabel,
  cancelLabel = '取消',
  danger = true,
  onConfirm,
  onCancel,
}) => {
  if (!open) return null;

  return (
    <div
      className="modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-labelledby="confirm-dialog-title"
      onClick={(e) => {
        if (e.target === e.currentTarget) onCancel();
      }}
    >
      <div className="modal-dialog">
        <h3 id="confirm-dialog-title" className="modal-dialog__title">
          {title}
        </h3>
        <p className="modal-dialog__body">{message}</p>
        <div className="modal-dialog__actions">
          <button type="button" className="btn" onClick={onCancel}>
            {cancelLabel}
          </button>
          <button
            type="button"
            className={`btn ${danger ? 'btn--danger' : 'btn--primary'}`}
            onClick={onConfirm}
          >
            {confirmLabel}
          </button>
        </div>
      </div>
    </div>
  );
};
