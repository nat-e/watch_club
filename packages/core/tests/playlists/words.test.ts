import type {Playlist} from '@watchclub/api';
import {describe, expect, it, vi} from 'vitest';
import {createI18n} from '../../src/l10n';
import {useDeleteConfirmation} from '../../src/playlists/words';

vi.mock('react-i18next', () => ({useTranslation: () => polish}));

const polish = createI18n('pl-PL', 'test', {'en-US': {}, 'fr-FR': {}, 'pl-PL': {}});

/** Returns a Playlist called Weekend, shared with these Users. */
function playlistSharedWith(usernames: readonly string[]): Playlist {
  // biome-ignore-start lint/style/useNamingConvention: the API uses snake_case field names
  const user = (username: string) => ({id: username, username, profile_picture_id: null});
  return {
    id: 'weekend',
    name: 'Weekend',
    is_to_watch: false,
    is_shared_unseen: false,
    owner: user('ada'),
    poster: null,
    content_counts: [],
    shared_with: usernames.map(username => ({user: user(username), access: 'view'})),
  };
  // biome-ignore-end lint/style/useNamingConvention: the API uses snake_case field names
}

describe('useDeleteConfirmation', () => {
  it('agrees with how many Users lose the Playlist, in Polish', () => {
    const confirmation = useDeleteConfirmation();
    const question = 'Usunąć playlistę Weekend? Tego nie da się cofnąć.';

    expect(confirmation(playlistSharedWith([]))).toBe(question);
    expect(confirmation(playlistSharedWith(['lea']))).toBe(
      `${question} Dostęp do niej straci też lea.`,
    );
    expect(confirmation(playlistSharedWith(['lea', 'vinz']))).toBe(
      `${question} Dostęp do niej stracą też lea i vinz.`,
    );
    expect(confirmation(playlistSharedWith(['bastou', 'lea', 'remy', 'vinz', 'zoe']))).toBe(
      `${question} Dostęp do niej stracą też bastou, lea, remy, vinz i zoe.`,
    );
  });
});
