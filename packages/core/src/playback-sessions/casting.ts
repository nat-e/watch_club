/**
 * Casting: the User moves what their Player shows to a TV. The app reaches the TV over Google Cast,
 * and only hands it a token: the TV then connects to the server itself, as any other Screen, and takes
 * the Playback Session over from the Player.
 */
import {cast, type PlayerSnapshot} from '@watchclub/api';
import {useEffect, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {useCurrentUser} from '../accounts/current-user';
import {currentInstanceUrl} from '../instance';
import type {ReadyStream, StreamPlayback} from '../playback/player';
import type {PlayingScreen} from './playback-session';
import type {ScreenCredentials, ScreenPlayer} from './screen';

/** The time a TV has to take over once the User picked it: it may not reach the Instance */
const CONNECT_TIMEOUT_MS = 20_000;

/** The way an app reaches TVs: Google's Web Sender in the web app, its native SDKs in the mobile one. */
export interface CastSender {
  /** Resolves with whether this device can cast here, even with no TV around */
  isAvailable: () => Promise<boolean>;
  /**
   * Shows the TVs around, and opens WatchClub's receiver page on the one the User picks. Resolves
   * with null when they close the list
   */
  connect: () => Promise<TvLink | null>;
}

/** A TV that shows WatchClub's receiver page. */
export interface TvLink {
  /** As Google Cast names it, such as Living Room */
  tvName: string;
  /** Sends the TV the token that connects it, with the address of the Instance that gave it */
  sendCredentials: (credentials: ScreenCredentials) => Promise<void>;
  /** Closes the receiver page */
  end: () => void;
}

/** The casts of a Player, one at a time. */
export interface Caster {
  /**
   * Lets the User pick a TV, then pauses the Player and has the TV go on with its stream from there.
   * When the TV didn't take over after 20 seconds, the Player goes on as before
   */
  cast: (player: CastingPlayer) => Promise<void>;
  /** Gives up on the TV: the Player goes on as before */
  cancel: () => void;
  /** Forgets the TV, which goes on without this Player, and the one the User is still picking */
  dispose: () => void;
}

/** The Player that casts, with its stream. */
export interface CastingPlayer {
  stream: Pick<ReadyStream, 'mediaFileId' | 'startingTracks' | 'screen'>;
  playback: Pick<StreamPlayback, 'position' | 'hasSession'>;
  player: Pick<ScreenPlayer, 'shown' | 'play' | 'pause'>;
}

/** The app's side of a caster, which shows how the cast goes. */
interface CasterListener {
  /** The name of the TV that's taking over, or null once the Player goes on */
  onConnecting: (tvName: string | null) => void;
  onFailed: () => void;
}

/** A cast, from the press on Cast until the TV took over, or until the Player goes on. */
interface Attempt {
  /** Has the Player go on as before. Nothing to do until the User picked a TV */
  resumePlayer: () => void;
}

/** Returns the caster of a Player, which reaches TVs through the sender. */
export function createCaster(sender: CastSender, {onConnecting, onFailed}: CasterListener): Caster {
  // The User can cancel, cast again or close the Player at any time: an attempt that's no longer
  // this one does nothing more
  let currentAttempt: Attempt | null = null;

  async function castToPickedTv(casting: CastingPlayer): Promise<void> {
    const {stream, playback, player} = casting;
    if (currentAttempt !== null) {
      return;
    }
    const attempt: Attempt = {resumePlayer: () => undefined};
    const isCurrent = () => currentAttempt === attempt;
    currentAttempt = attempt;
    // Before the list opens: a phone that locks meanwhile pauses the video, which the User didn't
    const isPaused = snapshotOf(casting).is_paused;

    try {
      const tv = await sender.connect();
      if (!isCurrent()) {
        tv?.end();
        return;
      }
      if (tv === null) {
        currentAttempt = null;
        return;
      }

      // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
      const shown: PlayerSnapshot = {...snapshotOf(casting), is_paused: isPaused};
      player.pause();
      stream.screen.setIsCasting(true);
      attempt.resumePlayer = () => {
        stream.screen.setIsCasting(false);
        tv.end();
        if (!isPaused) {
          player.play();
        }
        onConnecting(null);
      };
      onConnecting(tv.tvName);
      setTimeout(async () => {
        // A phone that was locked only hears that the TV took over once it wakes up, as the time
        // runs out
        if (isCurrent() && (await playback.hasSession()) && isCurrent()) {
          fail();
        }
      }, CONNECT_TIMEOUT_MS);

      const tvCredentials = await requestTvCredentials(stream.screen, tv.tvName, shown);
      if (isCurrent()) {
        await tv.sendCredentials(tvCredentials);
      }
    } catch {
      if (isCurrent()) {
        fail();
      }
    }
  }

  /** Has the Player go on in place of the TV. Does nothing once it already does. */
  function cancel() {
    const attempt = currentAttempt;
    currentAttempt = null;
    attempt?.resumePlayer();
  }

  function fail() {
    cancel();
    onFailed();
  }

  return {
    cast: castToPickedTv,
    cancel,
    dispose: () => {
      currentAttempt = null;
    },
  };
}

/**
 * Asks the Player's Instance for the credentials of the TV, to go on with what the Player shows. Throws
 * once the app signed in to another Instance.
 */
async function requestTvCredentials(
  screen: PlayingScreen,
  tvName: string,
  shown: PlayerSnapshot,
): Promise<ScreenCredentials> {
  const {instanceUrl} = screen.credentials;
  // The app's session token signs this request, and must not reach another Instance than its own
  if (currentInstanceUrl() !== instanceUrl) {
    throw new Error('The app signed in to another Instance than the Player');
  }

  const {data} = await cast({
    baseUrl: instanceUrl,
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    body: {screen_id: screen.id, tv_name: tvName, ...shown},
    throwOnError: true,
  });
  return {instanceUrl, token: data.token};
}

/** Returns what the Player shows, or what it's about to while its video loads. */
function snapshotOf({stream, playback, player}: CastingPlayer): PlayerSnapshot {
  return (
    player.shown()?.snapshot ?? {
      // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
      media_file_id: stream.mediaFileId,
      position_seconds: playback.position(),
      is_paused: false,
      // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
      tracks: stream.startingTracks,
      quality: null,
    }
  );
}

/** Casting from the Player, as its app draws it. */
export interface Casting {
  /** Casts to the TV the User picks, or null where this device can't cast */
  cast: (() => void) | null;
  /** The TV that's taking over, which covers the Player, or null */
  connecting: {
    /** Such as "Connecting to Living Room…" */
    label: string;
    cancel: () => void;
  } | null;
}

/**
 * Returns the casting of the Player, whose app passes how it reaches TVs. `onFailed` gets the message to
 * show when the TV couldn't take over. Once it does, the Player loses the Playback Session, and opens
 * the Remote.
 */
export function useCasting(
  sender: CastSender,
  player: CastingPlayer,
  onFailed: (message: string) => void,
): Casting {
  const {t} = useTranslation('core');
  const user = useCurrentUser();
  const [canCast, setCanCast] = useState(false);
  const [tvName, setTvName] = useState<string | null>(null);
  const [caster] = useState(() =>
    createCaster(sender, {
      onConnecting: connectingTvName => {
        setTvName(connectingTvName);
      },
      onFailed: () => {
        onFailed(
          user.is_instance_administrator
            ? t($ => $.core.casting.failedForAdministrator)
            : t($ => $.core.casting.failed),
        );
      },
    }),
  );

  useEffect(() => {
    void sender.isAvailable().then(isAvailable => {
      setCanCast(isAvailable);
    });
  }, [sender]);
  useEffect(() => caster.dispose, [caster]);

  return {
    cast: canCast
      ? () => {
          void caster.cast(player);
        }
      : null,
    connecting:
      tvName === null
        ? null
        : {
            label: t($ => $.core.casting.connecting, {tv: tvName}),
            cancel: caster.cancel,
          },
  };
}
