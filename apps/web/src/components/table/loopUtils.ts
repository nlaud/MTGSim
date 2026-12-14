export function formatRepeatCount(digits: string): string {
  const clean = digits.trim().replace(/^0+/, '');
  if (!clean) return '';
  return clean.replace(/\B(?=(\d{3})+(?!\d))/g, ',');
}
