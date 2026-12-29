import {describe, expect, it} from 'vitest';
import appConfig from '../app.config.js';

/** Returns the version code that Android gets for the app's version. */
function androidVersionCode(version: string) {
  return appConfig({config: {version, android: {}, ios: {infoPlist: {}}}}).android.versionCode;
}

describe('the Android version code', () => {
  it('grows with the version', () => {
    expect(androidVersionCode('0.3.1')).toBe(3001);
    expect(androidVersionCode('0.10.0')).toBe(10_000);
    expect(androidVersionCode('1.2.34')).toBe(1_002_034);
  });

  it('refuses a version that would get the code of another one', () => {
    expect(() => androidVersionCode('0.3.1000')).toThrow();
    expect(() => androidVersionCode('1.0.0-beta')).toThrow();
  });
});
