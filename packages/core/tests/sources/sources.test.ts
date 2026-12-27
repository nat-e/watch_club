import type {MediaType, ServarrAppKind, Source} from '@watchclub/api';
import {describe, expect, it} from 'vitest';
import {sourceLabels} from '../../src/sources/sources';

/** The names of the apps, as the web app gives them */
const APP_NAMES: Record<ServarrAppKind, string> = {
  radarr: 'Radarr',
  sonarr: 'Sonarr',
  sportarr: 'Sportarr',
  chaptarr: 'Chaptarr',
};

/** Returns a Filesystem Source of the folder, of the Media Type. */
function folder(id: string, path: string, mediaType: MediaType): Source {
  // biome-ignore lint/style/useNamingConvention: the API uses snake_case field names
  return {type: 'filesystem', id, path, media_type: mediaType, import_status: null};
}

/** Returns a Radarr Source at the URL. */
function radarr(id: string, url: string): Source {
  return {
    type: 'radarr',
    id,
    url,
    // biome-ignore-start lint/style/useNamingConvention: the API uses snake_case field names
    media_type: 'movie',
    quality_profile: {id: 4, name: 'HD-1080p'},
    root_folder_path: '/movies',
    local_root_folder_path: null,
    import_status: null,
    // biome-ignore-end lint/style/useNamingConvention: the API uses snake_case field names
  };
}

describe('sourceLabels', () => {
  it('names folders by the end of their path and apps by their name, by Media Type', () => {
    const labels = sourceLabels(
      [
        folder('books', '/media/books', 'ebook'),
        radarr('radarr', 'http://radarr:7878/'),
        folder('tv', '/tv', 'tv_show_episode'),
        folder('movies', '/media/movies/', 'movie'),
      ],
      APP_NAMES,
    );

    expect(labels.map(label => [label.source.id, label.name, label.place])).toEqual([
      ['movies', '…/movies', '/media/movies/'],
      ['radarr', 'Radarr', 'http://radarr:7878/'],
      ['tv', '/tv', '/tv'],
      ['books', '…/books', '/media/books'],
    ]);
  });

  it('tells apart the Sources that would have the same name', () => {
    const labels = sourceLabels(
      [
        folder('nas', '/mnt/nas/movies', 'movie'),
        folder('usb', '/usb/movies', 'movie'),
        radarr('4k', 'http://radarr-4k:7878/'),
        radarr('hd', 'http://radarr:7878/'),
      ],
      APP_NAMES,
    );

    expect(labels.map(label => label.name)).toEqual([
      '…/nas/movies',
      '/usb/movies',
      'Radarr · radarr-4k:7878',
      'Radarr · radarr:7878',
    ]);
  });
});
