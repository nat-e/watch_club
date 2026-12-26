/**
 * How the router reads and writes a URL's search parameters: as text, the way people write them,
 * such as `?genres=drama&genres=comedy&minRating=7`. Each route's `validateSearch` reads the values
 * it expects from that text, such as a number. TanStack Router's default reads and writes JSON
 * instead, which writes a list as `genres=%5B%22drama%22%5D`, and reads `query=1907` as a number.
 */

/**
 * Returns the search parameters of a URL's search, such as `?genres=drama`: each one given once as
 * text, and each one given several times as a list of its values.
 */
export function parseSearch(searchString: string): Record<string, string | string[]> {
  const search: Record<string, string | string[]> = {};
  for (const [key, value] of new URLSearchParams(searchString)) {
    const previous = search[key];
    search[key] = previous === undefined ? value : [...[previous].flat(), value];
  }
  return search;
}

/**
 * Returns the URL search of the parameters, such as `?genres=drama&genres=comedy`: each value as
 * text, and a list as the parameter once per value, as `parseSearch` reads them. It leaves out the
 * values that are undefined or null, and the empty lists.
 */
export function stringifySearch(search: Record<string, unknown>): string {
  const params = new URLSearchParams();
  for (const [key, value] of Object.entries(search)) {
    const values: unknown[] = Array.isArray(value) ? value : [value];
    for (const each of values) {
      if (each !== undefined && each !== null) {
        params.append(key, String(each));
      }
    }
  }
  const text = params.toString();
  return text === '' ? '' : `?${text}`;
}
