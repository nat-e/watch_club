import '@formatjs/intl-displaynames/polyfill-force.js';
import '@formatjs/intl-displaynames/locale-data/en.js';
import '@formatjs/intl-displaynames/locale-data/fr.js';
import '@formatjs/intl-displaynames/locale-data/pl.js';

import {languageLabel} from '@watchclub/core/l10n';
import {describe, expect, it} from 'vitest';

// The app's own source of names, as React Native has none: Node's would hide that it differs
describe("languageLabel with the app's polyfill", () => {
  it('names a language, then its region', () => {
    const names = (tag: string) =>
      ['en-US', 'fr-FR', 'pl-PL'].map(language => languageLabel(tag, language)?.name);

    expect(names('fr-CA')).toEqual(['French (Canada)', 'Français (Canada)', 'Francuski (Kanada)']);
    expect(names('nn')).toEqual(['Norwegian Nynorsk', 'Norvégien nynorsk', 'Norweski (nynorsk)']);
    expect(names('fa')).toEqual(['Persian', 'Persan', 'Perski']);
  });

  it('names it in lower case within a text, in French and Polish', () => {
    const namesInText = (tag: string) =>
      ['en-US', 'fr-FR', 'pl-PL'].map(language => languageLabel(tag, language)?.nameInText);

    expect(namesInText('fr-CA')).toEqual([
      'French (Canada)',
      'français (Canada)',
      'francuski (Kanada)',
    ]);
  });

  it('has nothing for a code that is no language', () => {
    expect(languageLabel('cn', 'en-US')).toBeNull();
  });
});
