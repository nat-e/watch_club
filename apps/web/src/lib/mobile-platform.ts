import type {MobilePlatform} from '@watchclub/core/mobile-app/app-links';
import {thisBrowserName} from '@/lib/browser-name';

/** Returns the platform of the phone or tablet that this page is open on, or null on a computer. */
export function thisMobilePlatform(): MobilePlatform | null {
  switch (thisBrowserName().system) {
    case 'Android':
      return 'android';
    case 'iPhone':
    case 'iPad':
      return 'ios';
    default:
      return null;
  }
}
