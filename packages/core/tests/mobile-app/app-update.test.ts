import {describe, expect, it} from 'vitest';
import {isAppUpdateAvailable} from '../../src/mobile-app/app-update';

describe('isAppUpdateAvailable', () => {
  it.each([
    ['0.3.0', '0.3.1'],
    ['0.3.9', '0.4.0'],
    ['0.9.0', '0.10.0'],
    ['0.10.5', '1.0.0'],
  ])('offers to update %s when the Instance runs %s', (appVersion, instanceVersion) => {
    expect(isAppUpdateAvailable(appVersion, instanceVersion)).toBe(true);
  });

  it.each([
    ['0.3.0', '0.3.0'],
    ['0.3.1', '0.3.0'],
    ['0.10.0', '0.9.0'],
    ['1.0.0', '0.10.5'],
  ])('offers nothing to %s when the Instance runs %s', (appVersion, instanceVersion) => {
    expect(isAppUpdateAvailable(appVersion, instanceVersion)).toBe(false);
  });

  it.each([
    ['0.3.0', '0.4.0-beta'],
    ['0.3.0', 'v0.4.0'],
    ['0.3.0', '0.4'],
    ['0.3.0', ''],
    ['', '0.4.0'],
  ])('offers nothing when a version is unreadable: %j and %j', (appVersion, instanceVersion) => {
    expect(isAppUpdateAvailable(appVersion, instanceVersion)).toBe(false);
  });
});
