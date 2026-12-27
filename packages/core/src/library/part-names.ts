/**
 * The names of the Parts a Media File holds. The TV's code bundles them, so they do without React and
 * i18next: each caller says "Part 2" in the User's language.
 */

/** A Part of a Media, as the API names it: Sportarr gives some a name, such as "Prelims". */
interface NamedPart {
  number: number;
  name: string | null;
}

/** Returns the names of the Parts a Media File holds, in watching order, such as "Prelims, Part 2". */
export function partNames(
  parts: readonly NamedPart[],
  numberedPart: (number: number) => string,
): string {
  // i18next-instrument-ignore: a separator, the same in every language
  return parts.map(part => part.name ?? numberedPart(part.number)).join(', ');
}
