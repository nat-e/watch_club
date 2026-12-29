/**
 * A Screen's link to the server: it says what its player shows, for the Remote on the User's other
 * devices, and follows what they do there. The Screen plays as well without it.
 *
 * Without React, as the TV's code uses it too.
 */
import type {
  LastPlaying,
  ScreenCommand,
  ScreenMessage,
  ScreenReport,
  ShownPlayback,
} from '@watchclub/api';
import {keepConnected} from '../keep-connected';

/**
 * The time a player gets to settle before its Screen reports a change: some say that they're paused for
 * an instant, as they start again after a seek.
 */
const SETTLE_MS = 300;

/** The seconds a video can be away from where the Remote has it before its Screen says where it is. */
const POSITION_TOLERANCE_SECONDS = 2;

/** A video player as its Screen drives it: one adapter for each video library. */
export interface ScreenPlayer {
  /**
   * Returns what it shows and offers, or null while it can't tell, such as while its video loads. A
   * video that waits for its next seconds isn't paused
   */
  shown: () => ShownPlayback | null;
  /**
   * Calls back when it plays, pauses or changes tracks, and as its position moves. Returns the function
   * that ends it
   */
  onChange: (listener: () => void) => () => void;
  play: () => void;
  pause: () => void;
  seek: (positionSeconds: number) => void;
  /** Does nothing when the video has no such track */
  pickAudio: (trackId: string) => void;
  /** Null turns them off. Does nothing when the video has no such track */
  pickSubtitles: (trackId: string | null) => void;
  /** Null for Auto. Does nothing when the video has no such Quality */
  pickQuality: (name: string | null) => void;
}

/** The command to play a Media File. */
export type OpenCommand = Extract<ScreenCommand, {kind: 'open'}>;

/**
 * The token that signs what a Screen asks, with the Instance that gave it: together, as the app can sign in
 * to another Instance while the Screen still plays.
 */
export interface ScreenCredentials {
  /** The Instance's address, such as `https://watchclub.example.com` */
  instanceUrl: string;
  /** The Screen token, from the answer to Play, or from the device that cast */
  token: string;
}

/** A Screen's side of its link. */
export interface ScreenOptions {
  credentials: ScreenCredentials;
  /**
   * Whether it connects at once, for a Chromecast, which first has to hear what to play. The others wait
   * until their player can say what it shows
   */
  connectsAtOnce?: boolean;
  onOpen: (command: OpenCommand) => void;
  /** Runs once the User stopped the Screen, from the Remote. The link is then closed for good */
  onStop: () => void;
  /**
   * Runs once another Screen has the User's Playback Session, or this device signed out. The link is then
   * closed for good
   */
  onReleased: () => void;
}

/** The link of a Screen, which stays the same from one Media File to the next. */
export interface ScreenLink {
  /**
   * Reports what this player shows, and has it follow the commands, in place of the last one. Returns the
   * function that ends it
   */
  control: (player: ScreenPlayer) => () => void;
  /** Returns what the player shows, as the Remote sees it */
  shown: () => ShownPlayback | null;
  /** Says that the video failed, without any URL, for a Screen that has no other way to say so */
  reportFailure: (error: string, isFatal: boolean) => void;
  /** Takes the Screen off the Remote until `connect`, such as while its app is in the background */
  disconnect: () => void;
  connect: () => void;
  /** Leaves the server for good */
  close: () => void;
}

/** The last report that the server heard, which the Remote moves on from. */
interface SentPlayback {
  shown: ShownPlayback;
  /** In milliseconds since the epoch */
  sentAt: number;
}

/** Links the Screen to its Instance. It connects again by itself when it loses its connection. */
export function connectScreen({
  credentials,
  connectsAtOnce = false,
  onOpen,
  onStop,
  onReleased,
}: ScreenOptions): ScreenLink {
  let player: ScreenPlayer | null = null;
  let socket: ScreenSocket | null = null;
  let lastSent: SentPlayback | null = null;
  let settleTimer: ReturnType<typeof setTimeout> | undefined;
  let isAway = false;
  let isClosed = false;

  /** Connects, unless the Screen is away or has nothing to say yet. */
  function connect() {
    const canConnect = connectsAtOnce || (player?.shown() ?? null) !== null;
    if (socket !== null || isAway || isClosed || !canConnect) {
      return;
    }
    socket = openSocket(socketUrl(credentials), {
      // The server may know nothing of the Screen
      onConnected: () => {
        lastSent = null;
        sendShown();
      },
      onMessage: handleMessage,
    });
  }

  function disconnect() {
    clearTimeout(settleTimer);
    settleTimer = undefined;
    socket?.close();
    socket = null;
  }

  function close() {
    isClosed = true;
    disconnect();
  }

  function handleMessage(message: ScreenMessage) {
    switch (message.kind) {
      case 'command':
        followCommand(message.command);
        break;
      case 'released':
        close();
        onReleased();
        break;
      case 'ping':
        socket?.send({kind: 'pong'});
        break;
    }
  }

  function followCommand(command: ScreenCommand) {
    switch (command.kind) {
      case 'open':
        onOpen(command);
        break;
      case 'play':
        player?.play();
        break;
      case 'pause':
        player?.pause();
        break;
      case 'seek':
        player?.seek(command.position_seconds);
        break;
      case 'pick_audio':
        player?.pickAudio(command.track_id);
        break;
      case 'pick_subtitles':
        player?.pickSubtitles(command.track_id);
        break;
      case 'pick_quality':
        player?.pickQuality(command.quality);
        break;
      case 'stop':
        close();
        onStop();
        break;
    }
  }

  function handleChange() {
    connect();
    settleTimer ??= setTimeout(() => {
      settleTimer = undefined;
      sendShown();
    }, SETTLE_MS);
  }

  /** Says what the player shows, unless the server already knows. */
  function sendShown() {
    const shown = player?.shown() ?? null;
    const isNews = shown !== null && (lastSent === null || hasChanged(lastSent, shown));
    if (isNews && socket?.send({kind: 'shown', ...shown}) === true) {
      lastSent = {shown, sentAt: Date.now()};
    }
  }

  if (connectsAtOnce) {
    connect();
  }

  return {
    control: controlled => {
      player = controlled;
      const stopListening = controlled.onChange(handleChange);
      handleChange();
      return () => {
        stopListening();
        if (player === controlled) {
          player = null;
        }
      };
    },
    shown: () => player?.shown() ?? null,
    reportFailure: (error, isFatal) => {
      // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
      socket?.send({kind: 'failed', error, is_fatal: isFatal});
    },
    disconnect: () => {
      isAway = true;
      disconnect();
    },
    connect: () => {
      isAway = false;
      connect();
    },
    close,
  };
}

/**
 * Returns whether the Remote can't work out what the Screen shows from the last report. That's how a seek
 * shows too: no player has to say that it did one.
 */
function hasChanged({shown: last, sentAt}: SentPlayback, shown: ShownPlayback): boolean {
  const secondsSince = last.snapshot.is_paused ? 0 : (Date.now() - sentAt) / 1000;
  const expectedPosition = last.snapshot.position_seconds + secondsSince;
  const distance = Math.abs(shown.snapshot.position_seconds - expectedPosition);
  return distance > POSITION_TOLERANCE_SECONDS || withoutPosition(shown) !== withoutPosition(last);
}

/** Returns all that the Screen shows but its position, to compare. */
function withoutPosition(shown: ShownPlayback): string {
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  return JSON.stringify({...shown, snapshot: {...shown.snapshot, position_seconds: 0}});
}

/** Returns what the Screen plays now, for the next Media File to go on in its languages. */
export function lastPlaying({snapshot}: ShownPlayback): LastPlaying {
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  return {media_file_id: snapshot.media_file_id, tracks: snapshot.tracks};
}

/** The connection to the server, which opens again by itself until it's closed. */
interface ScreenSocket {
  /** Sends the report, and returns whether it did: it doesn't while the connection is lost */
  send: (report: ScreenReport) => boolean;
  close: () => void;
}

function openSocket(
  url: string,
  {onConnected, onMessage}: {onConnected: () => void; onMessage: (message: ScreenMessage) => void},
): ScreenSocket {
  let socket: WebSocket | null = null;

  const close = keepConnected(({onHeard, onLost}) => {
    const openedSocket = new WebSocket(url);
    socket = openedSocket;
    openedSocket.onopen = onConnected;
    openedSocket.onclose = onLost;
    openedSocket.onmessage = event => {
      onHeard();
      // biome-ignore lint/nursery/noUnsafeTypeAssertion: the server sends the messages its OpenAPI document describes
      onMessage(JSON.parse(String(event.data)) as ScreenMessage);
    };
    return () => {
      // A lost one can take a minute to close: nothing it says counts anymore
      openedSocket.onopen = null;
      openedSocket.onclose = null;
      openedSocket.onmessage = null;
      openedSocket.close();
    };
  });

  return {
    send: report => {
      if (socket?.readyState !== WebSocket.OPEN) {
        return false;
      }
      socket.send(JSON.stringify(report));
      return true;
    },
    close,
  };
}

/** Returns the URL of the Screen's socket on its Instance. */
function socketUrl({instanceUrl, token}: ScreenCredentials): string {
  const url = new URL(`/api/screen?token=${encodeURIComponent(token)}`, instanceUrl);
  return url.toString().replace(/^http/, 'ws');
}
