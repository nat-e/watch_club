import {describe, expect, it} from 'vitest';
import {appDownloadUrl, availableAppUpdate, openAppUrl} from '../../src/mobile-app/mobile-app';

const DESTINATION = {
  instanceUrl: 'https://watchclub.example.com:8443',
  token: 'a-token_1',
  notInstalledUrl: 'https://watchclub.example.com:8443/get-app?not_installed=true#token=a-token_1',
};

describe('appDownloadUrl', () => {
  it("downloads the Android app of the Instance's version", () => {
    expect(appDownloadUrl('android', '0.3.0')).toBe(
      'https://github.com/nat-e/watch_club/releases/download/v0.3.0/watchclub-0.3.0.apk',
    );
  });

  it('opens the same TestFlight page on iPhones and iPads for every version', () => {
    expect(new URL(appDownloadUrl('ios', '0.3.0')).protocol).toBe('https:');
    expect(appDownloadUrl('ios', '0.4.0')).toBe(appDownloadUrl('ios', '0.3.0'));
  });
});

describe('availableAppUpdate', () => {
  it.each([
    ['0.3.0', '0.3.1'],
    ['0.3.9', '0.4.0'],
    ['0.9.0', '0.10.0'],
    ['0.10.5', '1.0.0'],
  ])('updates an Android app %s to its Instance in %s', (appVersion, instanceVersion) => {
    expect(availableAppUpdate('android', appVersion, instanceVersion)).toEqual({
      version: instanceVersion,
      downloadUrl: appDownloadUrl('android', instanceVersion),
    });
  });

  it.each([
    ['0.3.0', '0.3.0'],
    ['0.3.1', '0.3.0'],
    ['0.10.0', '0.9.0'],
    ['1.0.0', '0.10.5'],
  ])('has nothing for an app %s whose Instance is in %s', (appVersion, instanceVersion) => {
    expect(availableAppUpdate('android', appVersion, instanceVersion)).toBeNull();
  });

  it.each([
    ['0.3.0', '0.4.0-beta'],
    ['0.3.0', 'v0.4.0'],
    ['0.3.0', '0.4'],
    ['0.3.0', ''],
    ['', '0.4.0'],
  ])('has nothing when a version is unreadable: %j and %j', (appVersion, instanceVersion) => {
    expect(availableAppUpdate('android', appVersion, instanceVersion)).toBeNull();
  });

  it('updates an iPhone or iPad app from TestFlight', () => {
    expect(availableAppUpdate('ios', '0.3.0', '0.4.0')).toEqual({
      version: '0.4.0',
      downloadUrl: appDownloadUrl('ios', '0.4.0'),
    });
  });
});

describe('openAppUrl', () => {
  it('names our app on Android, and the page to go to without it', () => {
    const url = openAppUrl('android', DESTINATION);

    const [screen, intent] = url.split('#');
    expect(new URL(screen ?? '').searchParams.get('address')).toBe(DESTINATION.instanceUrl);
    expect(new URL(screen ?? '').searchParams.get('token')).toBe(DESTINATION.token);
    expect(screen).toMatch(/^intent:\/\/open\?/);
    expect(intent?.split(';')).toEqual([
      'Intent',
      'scheme=watchclub',
      'package=io.klabs.watchclub',
      `S.browser_fallback_url=${encodeURIComponent(DESTINATION.notInstalledUrl)}`,
      'end',
    ]);
  });

  it("opens the app's own scheme on iPhones and iPads", () => {
    expect(openAppUrl('ios', DESTINATION)).toBe(
      'watchclub://open?address=https%3A%2F%2Fwatchclub.example.com%3A8443&token=a-token_1',
    );
  });
});
