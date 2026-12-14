const WORDS = ['zero', 'one', 'two', 'three', 'four', 'five', 'six'];

function word(n: number): string {
  return WORDS[n] ?? n.toString();
}

export function modeRule(min: number, max: number, count: number): string {
  if (min === max) return `Choose ${word(min)}`;
  if (min === 0 && max >= count) return 'Choose any number';
  if (min === 1 && max >= count && count === 2) return 'Choose one or both';
  if (max >= count) return `Choose ${word(min)} or more`;
  return `Choose ${word(min)} to ${word(max)}`;
}
