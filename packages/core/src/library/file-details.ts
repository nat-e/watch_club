/**
 * The words that tell a Media File from another, which the Media Browser and the pop-ups of the
 * Versions and the downloads share.
 */
import type {Definition} from '@watchclub/api';
import {type LanguageLabel, languageLabel} from '../l10n';

/** The API's details that tell an ebook from the others. */
interface EbookFile {
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  file_name: string;
  /** Its extension, such as `epub` */
  format: string;
  /** In bytes */
  size: number;
}

/** The API's details that tell a video from the others, such as a Version or a Download. */
interface VideoFile {
  // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
  file_name: string;
  definition: Definition;
  is_hdr: boolean;
  /** In bytes */
  size: number;
  /** As BCP 47 tags */
  audio_languages: readonly string[];
  // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
}

/** The details that tell a file from the others, as the app's language writes them. */
export interface FileDetails {
  /** A video's Definition, with HDR, such as "4K HDR", or an ebook's format, such as "EPUB" */
  name: string;
  /** Such as "English, French", or empty for an ebook, or when its file doesn't say */
  audioLanguages: string;
  /** Such as "48.2 GB" */
  size: string;
  fileName: string;
}

/** Returns the details of a video, in `language`, such as `fr-FR`. */
export function videoFileDetails(video: VideoFile, language: string): FileDetails {
  const definition = definitionName(video.definition);
  const audioLanguages = eachLanguageOnce(
    video.audio_languages.map(code => languageLabel(code, language)),
  );
  return {
    // i18next-instrument-ignore: HDR has the same name in every language
    name: video.is_hdr ? `${definition} HDR` : definition,
    audioLanguages: capitalized(audioLanguages.map(({name}) => name).join(', '), language),
    size: formatSize(video.size, language),
    fileName: video.file_name,
  };
}

/** Returns the details of an ebook, in `language`, such as `fr-FR`. */
export function ebookFileDetails(ebook: EbookFile, language: string): FileDetails {
  return {
    name: ebook.format.toUpperCase(),
    audioLanguages: '',
    size: formatSize(ebook.size, language),
    fileName: ebook.file_name,
  };
}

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

/**
 * Returns a size in bytes as `language` writes it, in gigabytes, megabytes or, for a small ebook,
 * kilobytes.
 */
export function formatSize(bytes: number, language: string): string {
  const [unit, amount] = unitAndAmount(bytes);
  const format = new Intl.NumberFormat(language, {style: 'unit', unit, unitDisplay: 'short'});
  // An iPhone neither rounds an amount with a unit nor puts a space between both
  return format.format(Math.round(amount * 10) / 10).replace(/(\d)([A-Za-z])/, '$1\u00a0$2');
}

/** Returns the largest unit that the size has at least one of, and the size in it. */
function unitAndAmount(bytes: number): [unit: string, amount: number] {
  if (bytes >= 1e9) {
    return ['gigabyte', bytes / 1e9];
  }
  if (bytes >= 1e6) {
    return ['megabyte', bytes / 1e6];
  }
  return ['kilobyte', bytes / 1e3];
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

/** Returns the text with a capital, which French doesn't give its languages. */
function capitalized(text: string, language: string): string {
  return text.charAt(0).toLocaleUpperCase(language) + text.slice(1);
}
