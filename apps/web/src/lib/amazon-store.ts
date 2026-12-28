import {type AmazonStore, amazonStore} from '@watchclub/core/kindles/kindles';

/** Returns the Amazon store of the browser's region, or of the likeliest one for its language. */
export function browserAmazonStore(): AmazonStore {
  return amazonStore(new Intl.Locale(navigator.language).maximize().region ?? null);
}
