/**
 * The words that tell a video from another, which the Media Browser and the pop-up of the Versions
 * share.
 */
import type {Definition} from '@watchclub/api';
import type {LanguageLabel} from '../l10n';

/** Returns a Definition as the apps show it, the same in every language. */
export function definitionName(definition: Definition): string {
  switch (definition) {
    case 'sd':
      return 'SD';
    case '4k':
      return '4K';
    case '720p':
    case '1080p':
      return definition;
  }
}

/** Returns a size in bytes as `language` writes it, in gigabytes or, below one, megabytes. */
export function formatSize(bytes: number, language: string): string {
  const unit = bytes >= 1e9 ? 'gigabyte' : 'megabyte';
  const format = new Intl.NumberFormat(language, {
    style: 'unit',
    unit,
    unitDisplay: 'short',
    maximumFractionDigits: 1,
  });
  return format.format(unit === 'gigabyte' ? bytes / 1e9 : bytes / 1e6);
}

/** Returns the languages each once, in order, without the unknown ones. */
export function eachLanguageOnce(languages: ReadonlyArray<LanguageLabel | null>): LanguageLabel[] {
  const names = new Set<string>();
  return languages.filter((language): language is LanguageLabel => {
    if (language === null || names.has(language.name)) {
      return false;
    }
    names.add(language.name);
    return true;
  });
}
