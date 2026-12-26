/**
 * The words that tell a video from another, which the Media Browser and the pop-ups of the Versions
 * and the downloads share.
 */
import type {Definition} from '@watchclub/api';
import {type LanguageLabel, languageLabel} from '../l10n';

/** What the API says of a video to tell it from the others, such as a Version or a Download. */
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

/** The details that tell a video from the others, as the app's language writes them. */
export interface VideoFileDetails {
  /** Its Definition, with HDR, such as "4K HDR" */
  name: string;
  /** Such as "English, French", or empty when its file doesn't say */
  audioLanguages: string;
  /** Such as "48.2 GB" */
  size: string;
  fileName: string;
}

/** Returns the details of a video, in `language`, such as `fr-FR`. */
export function videoFileDetails(video: VideoFile, language: string): VideoFileDetails {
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
  const [unit, amount] = bytes >= 1e9 ? ['gigabyte', bytes / 1e9] : ['megabyte', bytes / 1e6];
  const format = new Intl.NumberFormat(language, {style: 'unit', unit, unitDisplay: 'short'});
  // An iPhone neither rounds an amount with a unit nor puts a space between both
  return format.format(Math.round(amount * 10) / 10).replace(/(\d)([A-Z])/, '$1\u00a0$2');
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
