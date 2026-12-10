import {useLocalSearchParams} from 'expo-router';
import {PlaylistScreen} from '@/components/playlists/playlist-screen';

/** A Playlist, which opens over the Playlists, under its name. */
export default function Playlist() {
  const {id} = useLocalSearchParams<{id: string}>();
  return <PlaylistScreen key={id} playlistId={id} />;
}
