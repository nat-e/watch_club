/** The browser this app runs in, as its User knows it, and the device it's on. */
import type {MobilePlatform} from '@watchclub/core/mobile-app/mobile-app';

/** A system that browsers run on, by its name. */
type SystemName = 'iPhone' | 'iPad' | 'Android' | 'ChromeOS' | 'Windows' | 'Mac' | 'Linux';

/** A browser and its system, such as Chrome and Mac, each null when it isn't a known one. */
export interface BrowserName {
  browser: string | null;
  system: SystemName | null;
}

/** The known browsers, by a word of their user agent. The first match wins, as most also claim to be Chrome and Safari */
const BROWSERS: ReadonlyArray<[RegExp, string]> = [
  [/\bEdg(e|A|iOS)?\//, 'Edge'],
  [/\bOPR\//, 'Opera'],
  [/\bSamsungBrowser\//, 'Samsung Internet'],
  [/\b(Firefox|FxiOS)\//, 'Firefox'],
  [/\b(Chrome|CriOS)\//, 'Chrome'],
  [/\bSafari\//, 'Safari'],
];

/** The known systems, by a word of the user agent. The first match wins, as Android also claims to be Linux */
const SYSTEMS: ReadonlyArray<[RegExp, SystemName]> = [
  [/\biPhone\b/, 'iPhone'],
  [/\biPad\b/, 'iPad'],
  [/\bAndroid\b/, 'Android'],
  [/\bCrOS\b/, 'ChromeOS'],
  [/\bWindows\b/, 'Windows'],
  [/\bMacintosh\b/, 'Mac'],
  [/\bLinux\b/, 'Linux'],
];

/** Returns the names of the browser that this page is open in, and of its system. */
export function thisBrowserName(): BrowserName {
  return parseBrowserName(navigator.userAgent, navigator.maxTouchPoints > 1);
}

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

/** Returns the names of the browser with this user agent, and of its system. */
export function parseBrowserName(userAgent: string, hasTouchScreen: boolean): BrowserName {
  const nameIn = <Name extends string>(names: ReadonlyArray<[RegExp, Name]>) =>
    names.find(([word]) => word.test(userAgent))?.[1] ?? null;
  const system = nameIn(SYSTEMS);
  return {
    browser: nameIn(BROWSERS),
    // Safari on an iPad says it's on a Mac, and no Mac has a touch screen
    system: system === 'Mac' && hasTouchScreen ? 'iPad' : system,
  };
}
