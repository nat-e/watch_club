import type {ServarrAppKind} from '@watchclub/api';
import type {SourceType} from '@watchclub/core/sources/sources';
import {HardDriveIcon} from 'lucide-react';
import chaptarrLogo from '@/components/sources/logos/chaptarr.png';
import radarrLogo from '@/components/sources/logos/radarr.svg';
import sonarrLogo from '@/components/sources/logos/sonarr.svg';
import sportarrLogo from '@/components/sources/logos/sportarr.webp';

/**
 * The logo of each app, from its repository. Radarr's is the one its dark theme shows, as the
 * other one is dark too.
 */
const LOGOS: Record<ServarrAppKind, string> = {
  radarr: radarrLogo,
  sonarr: sonarrLogo,
  sportarr: sportarrLogo,
  chaptarr: chaptarrLogo,
};

/**
 * The icon of a Source Type: a hard drive for the Filesystem, or the app's logo. Screen readers
 * skip it, as a name goes beside it.
 */
export function SourceTypeIcon({type, className}: {type: SourceType; className: string}) {
  if (type === 'filesystem') {
    return <HardDriveIcon aria-hidden="true" className={className} />;
  }
  return <img src={LOGOS[type]} alt="" className={className} />;
}
