const MAX_KEY_LENGTH = 200;
const IMAGE_EXTENSION_RE = /\.(?:png|jpe?g|gif|webp|svg|ico)$/i;
const CONTROL_CHAR_RE = /[\x00-\x1f\x7f]/;

export function sanitizeIconCategoryName(categoryName) {
  const normalized = String(categoryName || 'common')
    .replace(/[\\/:*?"<>|\x00-\x1f\x7f]/g, '_')
    .trim()
    .slice(0, 100);
  return normalized || 'common';
}

export function validateIconKey(rawKey) {
  if (typeof rawKey !== 'string') return null;

  const key = rawKey.trim();
  if (!key || key.length > MAX_KEY_LENGTH) return null;
  if (key.startsWith('/') || key.includes('\\') || CONTROL_CHAR_RE.test(key)) return null;

  const segments = key.split('/');
  if (segments.some((segment) => !segment || segment === '.' || segment === '..')) {
    return null;
  }

  if (!IMAGE_EXTENSION_RE.test(key)) return null;
  return key;
}
