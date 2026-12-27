/** Four characters that stand for an English text in the languages, which would otherwise repeat all of them. */
export function short(text: string) {
  let sum = 0;
  for (let i = 0; i < text.length; i++) sum = Math.imul(sum, 31) + text.charCodeAt(i) | 0;
  return (sum >>> 0).toString(36).slice(-4).padStart(4, '0');
}
