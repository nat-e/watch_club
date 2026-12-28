import {describe, expect, it} from 'vitest';
import {LOCALES, languageLabel} from '../src/l10n';
import {languagesToPick, matchesLanguageSearch} from '../src/languages';

describe('languagesToPick', () => {
  it("names them in the app's language, in its alphabetical order", () => {
    const names = languagesToPick('fr-FR').map(({name}) => name);

    expect(names).toEqual(expect.arrayContaining(['Coréen', 'Danois']));
    expect(names).toEqual(names.toSorted((one, other) => one.localeCompare(other, 'fr-FR')));
  });

  it('gives each language once, with the tag the server saves', () => {
    const tags = languagesToPick('en-US').map(({tag}) => tag);

    expect(new Set(tags).size).toBe(tags.length);
    expect(tags).toEqual(Intl.getCanonicalLocales(tags));
  });
});

describe('matchesLanguageSearch', () => {
  /** Returns the tags of the languages that the search finds, in an app in English. */
  function search(text: string): string[] {
    return languagesToPick('en-US')
      .filter(language => matchesLanguageSearch(language, text))
      .map(({tag}) => tag);
  }

  it.each(['Korean', 'kor', '한국어', ' KOREAN '])('finds Korean with "%s"', text => {
    expect(search(text)).toContain('ko');
  });

  it('finds a language by its code, and without its accents', () => {
    expect(search('da')).toContain('da');
    expect(search('pt-br')).toEqual(['pt-BR']);
    expect(search('francais')).toEqual(expect.arrayContaining(['fr', 'fr-CA']));
  });

  it('needs every word, at the start of one of the language', () => {
    expect(search('french can')).toEqual(['fr-CA']);
    expect(search('orean')).toEqual([]);
  });

  it.each(LOCALES)('finds each language by its names and its tag, in an app in %s', locale => {
    const missed = languagesToPick(locale).flatMap(language => {
      const ownName = languageLabel(language.tag, language.tag)?.name ?? language.tag;
      return [language.name, ownName, language.tag].filter(
        search => !matchesLanguageSearch(language, search),
      );
    });

    expect(missed).toEqual([]);
  });

  it('finds them by names of several words, with marks or punctuation', () => {
    expect(search('हिन्दी')).toEqual(['hi']);
    expect(search('French (France)')).toEqual(['fr-FR']);
    expect(search('Luba-Katanga')).toEqual(['lu']);
  });

  it('finds them all before a search', () => {
    expect(search('')).toHaveLength(languagesToPick('en-US').length);
  });
});
