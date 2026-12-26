import {describe, expect, it} from 'vitest';
import {parseBrowserName} from '@/lib/browser-name';

const CHROME_ON_MAC =
  'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36';
const SAFARI_ON_MAC =
  'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.1 Safari/605.1.15';

describe('parseBrowserName', () => {
  it.each([
    [CHROME_ON_MAC, 'Chrome', 'Mac'],
    [`${CHROME_ON_MAC} Edg/143.0.0.0`, 'Edge', 'Mac'],
    [SAFARI_ON_MAC, 'Safari', 'Mac'],
    [
      'Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:146.0) Gecko/20100101 Firefox/146.0',
      'Firefox',
      'Windows',
    ],
    [
      'Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Mobile Safari/537.36',
      'Chrome',
      'Android',
    ],
    ['Lynx/2.9.2', null, null],
  ])('reads %s', (userAgent, browser, system) => {
    expect(parseBrowserName(userAgent, /* hasTouchScreen= */ false)).toEqual({browser, system});
  });

  it('tells an iPad from a Mac', () => {
    expect(parseBrowserName(SAFARI_ON_MAC, /* hasTouchScreen= */ true)).toEqual({
      browser: 'Safari',
      system: 'iPad',
    });
  });
});
