import {describe, expect, it} from 'vitest';
import {androidDownloadUrl, appDownloadUrl, openAppUrl} from '../../src/mobile-app/app-links';

const DESTINATION = {
  instanceUrl: 'https://watchclub.example.com:8443',
  token: 'a-token_1',
  notInstalledUrl: 'https://watchclub.example.com:8443/get-app?not_installed=true#token=a-token_1',
};

describe('androidDownloadUrl', () => {
  it("downloads the Android app of the Instance's version", () => {
    expect(androidDownloadUrl('0.3.0')).toBe(
      'https://github.com/nat-e/watch_club/releases/download/v0.3.0/watchclub-0.3.0.apk',
    );
  });
});

describe('appDownloadUrl', () => {
  it("downloads the platform's app, which iPhones and iPads don't have yet", () => {
    expect(appDownloadUrl('android', '0.3.0')).toBe(androidDownloadUrl('0.3.0'));
    expect(appDownloadUrl('ios', '0.3.0')).toBeNull();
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
      'package=club.watch.app',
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
