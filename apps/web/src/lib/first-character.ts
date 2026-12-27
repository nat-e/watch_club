const GRAPHEME_SEGMENTER = new Intl.Segmenter(undefined, {granularity: 'grapheme'});

/**
 * Returns the first character of a text as its reader sees it, such as a flag, an emoji or a letter
 * with its accent, even when it's made of several code points. It's empty for an empty text.
 */
export function firstCharacter(text: string): string {
  const [first] = GRAPHEME_SEGMENTER.segment(text);
  return first?.segment ?? '';
}
