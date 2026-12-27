import {describe, expect, it} from 'vitest';
import {
  createI18n,
  formatRelativeTime,
  formatTimeAgo,
  languageLabel,
  negotiateLocale,
} from '../src/l10n';

declare module 'i18next' {
  interface ResourceNamespaceMap {
    test: {greeting: 'Hello {{name}}'; farewell: 'Goodbye'};
  }
}

describe('negotiateLocale', () => {
  it('picks the Locale of the language the user prefers', () => {
    expect(negotiateLocale(['fr-CA', 'en-US'])).toBe('fr-FR');
    expect(negotiateLocale(['en-GB'])).toBe('en-US');
    expect(negotiateLocale(['fr'])).toBe('fr-FR');
    expect(negotiateLocale(['pl'])).toBe('pl-PL');
    expect(negotiateLocale(['pl-PL'])).toBe('pl-PL');
  });

  it('falls back to English for other languages', () => {
    expect(negotiateLocale(['de-DE'])).toBe('en-US');
    expect(negotiateLocale([])).toBe('en-US');
  });
});

describe('createI18n', () => {
  const i18n = createI18n('fr-FR', 'test', {
    'en-US': {greeting: 'Hello {{name}}', farewell: 'Goodbye'},
    'fr-FR': {greeting: 'Bonjour {{name}}'},
    'pl-PL': {},
  });

  it("translates the shared messages and the app's own", () => {
    expect(i18n.t($ => $.core.home.title)).toBe('Accueil');
    expect(i18n.t($ => $.test.greeting, {name: 'Ada'})).toBe('Bonjour Ada');
  });

  it('falls back to English', () => {
    expect(i18n.t($ => $.test.farewell)).toBe('Goodbye');
  });

  it('picks the plural form Polish uses for each count', () => {
    const polish = createI18n('pl-PL');

    const seasons = [1, 2, 5, 12, 22].map(count =>
      polish.t($ => $.core.contents.seasonCount, {count}),
    );

    expect(seasons).toEqual(['1 sezon', '2 sezony', '5 sezonów', '12 sezonów', '22 sezony']);
  });
});

describe('formatRelativeTime', () => {
  const now = Date.parse('2026-11-20T12:00:00Z');

  it('counts in the largest unit the time spans', () => {
    expect(formatRelativeTime('2026-11-27T11:59:00Z', 'en-US', now)).toBe('in 7 days');
    expect(formatRelativeTime('2026-08-20T12:00:00Z', 'en-US', now)).toBe('3 months ago');
    expect(formatRelativeTime('2026-11-20T09:00:00Z', 'fr-FR', now)).toBe('il y a 3 heures');
  });

  it('names the nearest days', () => {
    expect(formatRelativeTime('2026-11-19T12:00:00Z', 'en-US', now)).toBe('yesterday');
    expect(formatRelativeTime('2026-11-20T12:00:00Z', 'en-US', now)).toBe('now');
  });
});

describe('formatTimeAgo', () => {
  const now = Date.parse('2026-11-20T12:00:00Z');

  it('says how long ago a moment was', () => {
    expect(formatTimeAgo('2026-11-20T09:00:00Z', 'en-US', now)).toBe('3 hours ago');
  });

  it("is now for a moment ahead of the device's clock", () => {
    expect(formatTimeAgo('2026-11-20T12:00:02Z', 'en-US', now)).toBe('now');
  });
});

describe('languageLabel', () => {
  it('names a language and flags its country, or the one that speaks it most', () => {
    expect(languageLabel('fr', 'en-US')).toEqual({
      name: 'French',
      nameInText: 'French',
      flag: '🇫🇷',
    });
    expect(languageLabel('pt-BR', 'fr-FR')?.flag).toBe('🇧🇷');
  });

  it("flags a region that's no country with the language's likeliest country", () => {
    expect(languageLabel('es-419', 'en-US')?.flag).toBe('🇪🇸');
    expect(languageLabel('eo', 'en-US')?.flag).toBe('🌐');
  });

  it('names the language, then its region, in lower case only within a text', () => {
    expect(languageLabel('fr-CA', 'en-US')).toMatchObject({
      name: 'French (Canada)',
      nameInText: 'French (Canada)',
    });
    expect(languageLabel('fr-CA', 'fr-FR')).toMatchObject({
      name: 'Français (Canada)',
      nameInText: 'français (Canada)',
    });
    expect(languageLabel('nn', 'pl-PL')?.name).toBe('Norweski (nynorsk)');
  });

  it("has nothing for a tag that isn't a language, or that has no name", () => {
    expect(languageLabel('not a language', 'en-US')).toBeNull();
    expect(languageLabel('cn', 'en-US')).toBeNull();
  });
});
