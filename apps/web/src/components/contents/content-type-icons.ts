import type {ContentType, MediaType} from '@watchclub/api';
import {BookIcon, FilmIcon, type LucideIcon, TrophyIcon, TvIcon} from 'lucide-react';

/** The icon of each Content Type, such as a film reel for Movies */
export const CONTENT_TYPE_ICONS: Record<ContentType, LucideIcon> = {
  movie: FilmIcon,
  // biome-ignore lint/style/useNamingConvention: the API's Content Types are snake_case
  tv_show: TvIcon,
  // biome-ignore lint/style/useNamingConvention: the API's Content Types are snake_case
  sports_event: TrophyIcon,
  book: BookIcon,
};

/** The icon of each Media Type, as of the Content Type its Media belong to */
export const MEDIA_TYPE_ICONS: Record<MediaType, LucideIcon> = {
  movie: FilmIcon,
  // biome-ignore lint/style/useNamingConvention: the API's Media Types are snake_case
  tv_show_episode: TvIcon,
  // biome-ignore lint/style/useNamingConvention: the API's Media Types are snake_case
  sports_event: TrophyIcon,
  ebook: BookIcon,
};
