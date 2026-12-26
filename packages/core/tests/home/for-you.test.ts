import type {ContentType} from '@watchclub/api';
import {describe, expect, it} from 'vitest';
import {completedRequestReason} from '../../src/home/for-you';
import {createI18n} from '../../src/l10n';

const CONTENT_TYPES: ContentType[] = ['movie', 'tv_show', 'sports_event', 'book'];

describe('completedRequestReason', () => {
  it('names the type of the Content', () => {
    const t = createI18n('en-US', 'test', {'en-US': {}, 'fr-FR': {}, 'pl-PL': {}}).getFixedT(
      'en-US',
      'core',
    );

    expect(CONTENT_TYPES.map(contentType => completedRequestReason(contentType, t))).toEqual([
      'Your movie is ready',
      'Your TV show is ready',
      'Your sports event is ready',
      'Your book is ready',
    ]);
  });

  it('agrees with the gender of the type in French', () => {
    const t = createI18n('fr-FR', 'test', {'en-US': {}, 'fr-FR': {}, 'pl-PL': {}}).getFixedT(
      'fr-FR',
      'core',
    );

    expect(CONTENT_TYPES.map(contentType => completedRequestReason(contentType, t))).toEqual([
      'Ton film est prêt',
      'Ta série est prête',
      'Ton contenu est prêt',
      'Ton livre est prêt',
    ]);
  });
});
