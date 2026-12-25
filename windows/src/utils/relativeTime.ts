/**
 * Chinese relative timestamp formatting matching macOS `RelativeTimeFormatter`.
 */
export function formatRelativeTime(isoOrDate: string | Date, now: Date = new Date()): string {
  const date = typeof isoOrDate === 'string' ? new Date(isoOrDate) : isoOrDate;
  if (Number.isNaN(date.getTime())) {
    return '';
  }

  const intervalSec = Math.max(0, (now.getTime() - date.getTime()) / 1000);
  if (intervalSec < 45) {
    return '刚刚';
  }

  const minutes = Math.floor(intervalSec / 60);
  if (minutes < 60) {
    return `${minutes} 分钟前`;
  }

  const hours = Math.floor(intervalSec / 3600);
  if (hours < 24) {
    return `${hours} 小时前`;
  }

  const yesterdayStart = new Date(now.getFullYear(), now.getMonth(), now.getDate() - 1);
  const todayStart = new Date(now.getFullYear(), now.getMonth(), now.getDate());
  if (date >= yesterdayStart && date < todayStart) {
    return '昨天';
  }

  const days = Math.floor(intervalSec / 86400);
  if (days < 30) {
    return `${days} 天前`;
  }

  const months = Math.floor(days / 30);
  if (months < 12) {
    return `${months} 个月前`;
  }

  return `${Math.floor(days / 365)} 年前`;
}

export function formatAbsoluteTime(isoOrDate: string | Date): string {
  const date = typeof isoOrDate === 'string' ? new Date(isoOrDate) : isoOrDate;
  if (Number.isNaN(date.getTime())) {
    return '';
  }
  return date.toLocaleString('zh-CN', {
    year: 'numeric',
    month: '2-digit',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
  });
}
