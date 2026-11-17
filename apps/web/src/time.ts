export function formatCheckTime(raw: string | null | undefined): string | null {
  if (!raw) {
    return null;
  }
  const clean = raw.startsWith('checked ') ? raw.slice(8).trim() : raw.trim();
  if (!clean) {
    return null;
  }

  if (/^\d{1,2}:\d{2}$/.test(clean)) {
    return `checked ${clean}`;
  }

  const date = new Date(clean);
  if (isNaN(date.getTime())) {
    return `checked ${clean}`;
  }

  const now = new Date();
  const isToday =
    date.getFullYear() === now.getFullYear() &&
    date.getMonth() === now.getMonth() &&
    date.getDate() === now.getDate();

  if (isToday) {
    const hours = date.getHours().toString().padStart(2, '0');
    const minutes = date.getMinutes().toString().padStart(2, '0');
    return `checked ${hours}:${minutes}`;
  }

  const year = date.getFullYear().toString();
  const month = (date.getMonth() + 1).toString().padStart(2, '0');
  const day = date.getDate().toString().padStart(2, '0');
  return `checked ${year}-${month}-${day}`;
}
