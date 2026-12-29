import {type AmazonStore, amazonStore} from '@watchclub/core/kindles/kindles';
import {getLocales} from 'expo-localization';

/** Returns the Amazon store of the device's region. */
export function deviceAmazonStore(): AmazonStore {
  return amazonStore(getLocales()[0]?.regionCode ?? null);
}
