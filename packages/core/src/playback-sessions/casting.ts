/**
 * Casting: the User moves what their Player shows to a TV. The app reaches the TV over Google Cast,
 * and only hands it a token: the TV then connects to the server itself, and takes the Playback
 * Session over from the Player.
 */
import {cast, getPlaybackSession, type PlayerCast, type PlayingTracks} from '@watchclub/api';
import {useEffect, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {useCurrentUser} from '../accounts/current-user';
import type {ReadyStream} from '../playback/player';

/** The time a TV has to take over once the User picked it: it may not reach the Instance */
const CONNECT_TIMEOUT_MS = 20_000;

/** The way an app reaches TVs: Google's Web Sender in the web app. */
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
  /** Sends the TV this Instance's address, with the token that connects it */
  sendToken: (token: string) => Promise<void>;
  /** Closes the receiver page */
  end: () => void;
}

/** The Player that casts, as its app controls it. */
export interface CastingPlayer {
  /** Returns what it shows now, which the TV goes on from */
  snapshot: () => PlayerSnapshot;
  pause: () => void;
  play: () => void;
}

/** The tracks and the Quality that a Player plays. */
export interface PlayingStreams {
  /** Null when the Player can't tell, which starts the TV on the User's preferred tracks */
  tracks: PlayingTracks | null;
  /** The name of the Quality the User picked, such as `720p`, or null for Auto */
  quality: string | null;
}

/** The state of a Player as its User casts. */
export interface PlayerSnapshot extends PlayingStreams {
  positionSeconds: number;
  isPaused: boolean;
}

/** The casts of a Player, one at a time. */
export interface Caster {
  /**
   * Lets the User pick a TV, then pauses the Player and has the TV go on with its stream from there.
   * When the TV didn't take over after 20 seconds, the Player goes on as before
   */
  cast: (stream: ReadyStream, player: CastingPlayer) => Promise<void>;
  /** Gives up on the TV: the Player goes on as before */
  cancel: () => void;
  /** Forgets the TV, which goes on without this Player, and the one the User is still picking */
  dispose: () => void;
}

/** The app's side of a caster, which shows how the cast goes. */
interface CasterListener {
  /** The name of the TV that's taking over, or null once the Player goes on */
  onConnecting: (tvName: string | null) => void;
  onFailed: () => void;
}

/** A TV that's taking over from the Player. */
interface HandOver {
  tv: TvLink;
  /** Has the Player go on as before */
  resumePlayer: () => void;
  timeout: ReturnType<typeof setTimeout>;
}

/** Returns the caster of a Player, which reaches TVs through the sender. */
export function createCaster(sender: CastSender, {onConnecting, onFailed}: CasterListener): Caster {
  // The pick that's on, which `dispose` forgets: the list of TVs stays open once the Player is gone
  let currentPick: symbol | null = null;
  let handOver: HandOver | null = null;

  async function castToPickedTv(stream: ReadyStream, player: CastingPlayer): Promise<void> {
    if (currentPick !== null || handOver !== null) {
      return;
    }

    const pick = Symbol('pick');
    currentPick = pick;
    // Before the list opens: a phone that locks meanwhile pauses the video, which the User didn't
    const {isPaused} = player.snapshot();
    let tv: TvLink | null = null;
    let hasFailed = false;
    try {
      tv = await sender.connect();
    } catch {
      hasFailed = true;
    }
    if (currentPick !== pick) {
      tv?.end();
      return;
    }
    currentPick = null;
    if (hasFailed) {
      onFailed();
    }
    if (tv === null) {
      return;
    }

    const shown = {...player.snapshot(), isPaused};
    player.pause();
    const thisHandOver: HandOver = {
      tv,
      resumePlayer: () => {
        if (!isPaused) {
          player.play();
        }
      },
      timeout: setTimeout(() => {
        void failUnlessTaken(stream.screenId, thisHandOver);
      }, CONNECT_TIMEOUT_MS),
    };
    handOver = thisHandOver;
    onConnecting(tv.tvName);

    // The User may cancel at any time, and then cast again
    const isStillHandingOver = () => handOver === thisHandOver;
    try {
      const body = playerCast(tv.tvName, stream, shown);
      const {data} = await cast({body, throwOnError: true});
      if (isStillHandingOver()) {
        await tv.sendToken(data.token);
      }
    } catch {
      if (isStillHandingOver()) {
        fail();
      }
    }
  }

  /**
   * Gives up on a TV that didn't take over in time, unless the Player no longer has the Playback
   * Session. A phone that was locked only hears that once it wakes up, as the time runs out.
   */
  async function failUnlessTaken(screenId: string, lateHandOver: HandOver): Promise<void> {
    const isTaken = await isPlaybackSessionTaken(screenId);
    if (!isTaken && handOver === lateHandOver) {
      fail();
    }
  }

  /** Has the Player go on in place of the TV. Does nothing once it already does. */
  function cancel() {
    if (handOver === null) {
      return;
    }
    const {tv, resumePlayer, timeout} = handOver;
    handOver = null;
    clearTimeout(timeout);
    tv.end();
    resumePlayer();
    onConnecting(null);
  }

  function fail() {
    cancel();
    onFailed();
  }

  return {
    cast: castToPickedTv,
    cancel,
    dispose: () => {
      currentPick = null;
      clearTimeout(handOver?.timeout);
      handOver = null;
    },
  };
}

/** Returns whether the TV, or another Screen, took the Playback Session, or false when the API can't say. */
async function isPlaybackSessionTaken(screenId: string): Promise<boolean> {
  try {
    const {data: session} = await getPlaybackSession({throwOnError: true});
    return session?.screen_id !== screenId;
  } catch {
    return false;
  }
}

/** Returns what the API needs to know of a Player that casts to the TV. */
function playerCast(
  tvName: string,
  {screenId, mediaId, mediaFileId}: ReadyStream,
  {positionSeconds, isPaused, tracks, quality}: PlayerSnapshot,
): PlayerCast {
  return {
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    screen_id: screenId,
    media_id: mediaId,
    media_file_id: mediaFileId,
    tv_name: tvName,
    position_seconds: positionSeconds,
    is_paused: isPaused,
    tracks,
    quality,
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
  };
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
 * Returns the casting of the stream that the Player plays, whose app passes how it reaches TVs and
 * controls its player. `onFailed` gets the message to show when the TV couldn't take over. Once it
 * does, the Player hears that the User is on a TV.
 */
export function useCasting(
  sender: CastSender,
  stream: ReadyStream,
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
          void caster.cast(stream, player);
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
