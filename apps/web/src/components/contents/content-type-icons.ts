import type {ContentType} from '@watchclub/api';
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
