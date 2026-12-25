import React, { useState } from 'react';
import type { HotKeyDto } from '../types';
import { parseHotKeyFromEvent } from '../utils/hotKey';

export interface HotKeyRecorderProps {
  hotKey: HotKeyDto;
  onChange: (keyCode: number, modifiers: number, key: string) => void | Promise<void>;
  onValidationError?: (message: string | null) => void;
}

export const HotKeyRecorder: React.FC<HotKeyRecorderProps> = ({
  hotKey,
  onChange,
  onValidationError,
}) => {
  const [isRecording, setIsRecording] = useState(false);

  const handleKeyDown = (e: React.KeyboardEvent<HTMLButtonElement>) => {
    if (!isRecording) {
      if (e.key === 'Enter' || e.key === ' ') {
        e.preventDefault();
        setIsRecording(true);
        onValidationError?.(null);
      }
      return;
    }

    e.preventDefault();
    e.stopPropagation();

    if (e.key === 'Escape') {
      setIsRecording(false);
      onValidationError?.(null);
      e.currentTarget.blur();
      return;
    }

    const parsed = parseHotKeyFromEvent({
      key: e.key,
      code: e.code,
      ctrlKey: e.ctrlKey,
      altKey: e.altKey,
      shiftKey: e.shiftKey,
      metaKey: e.metaKey,
    });

    if (!parsed.ok) {
      onValidationError?.(parsed.reason);
      return;
    }

    setIsRecording(false);
    onValidationError?.(null);
    void onChange(parsed.keyCode, parsed.modifiers, parsed.key);
    e.currentTarget.blur();
  };

  return (
    <button
      type="button"
      data-testid="hotkey-recorder"
      aria-label={isRecording ? '正在录制快捷键，请按下组合键或按 Esc 取消' : `当前全局快捷键 ${hotKey.displayName}，点击录制新快捷键`}
      className={`hotkey-recorder${isRecording ? ' hotkey-recorder--recording' : ''}`}
      onClick={() => {
        setIsRecording(true);
        onValidationError?.(null);
      }}
      onBlur={() => setIsRecording(false)}
      onKeyDown={handleKeyDown}
    >
      {isRecording ? '请按下组合键…' : hotKey.displayName}
    </button>
  );
};
