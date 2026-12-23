/** The TV's connection to the server, which opens again by itself when it's lost. */
import type {TvMessage, TvReport} from '@watchclub/api';

/**
 * The time the TV hears nothing, not even a ping, before it counts the connection as lost. Twice the
 * 15 seconds between two pings, so one lost ping doesn't end it.
 */
const SILENCE_TIMEOUT_MS = 30_000;

/** The time the TV waits before it connects again, after each failure in a row */
const RETRY_DELAYS_MS = [1_000, 2_000, 5_000, 15_000, 30_000];

/** A connection to the server, until it says `stop` or `close` ends it. */
export interface Connection {
  /** Sends the report, or drops it while the connection is lost */
  send: (report: TvReport) => void;
  close: () => void;
}

/** An instruction of the server to the TV. The connection answers its pings by itself. */
export type TvInstruction = Exclude<TvMessage, {kind: 'ping'}>;

/**
 * Connects to the server with the TV token, and hands over what it says. When the connection is lost,
 * it opens again with the same token, and the server says again what to play. After a `stop`, it
 * never does.
 */
export function connect(
  origin: string,
  token: string,
  onInstruction: (instruction: TvInstruction) => void,
): Connection {
  const url = `${origin.replace(/^http/, 'ws')}/api/tv?token=${encodeURIComponent(token)}`;
  let socket: WebSocket | null = null;
  let silenceTimer: ReturnType<typeof setTimeout> | undefined;
  let retryTimer: ReturnType<typeof setTimeout> | undefined;
  let consecutiveFailures = 0;

  function openSocket() {
    socket = new WebSocket(url);
    // From the attempt on, as a server may take it and never answer
    restartSilenceTimer();
    socket.onclose = reopenSocketLater;
    socket.onmessage = event => {
      consecutiveFailures = 0;
      restartSilenceTimer();
      // biome-ignore lint/nursery/noUnsafeTypeAssertion: the server sends the messages its OpenAPI document describes
      handleMessage(JSON.parse(String(event.data)) as TvMessage);
    };
  }

  function handleMessage(message: TvMessage) {
    if (message.kind === 'ping') {
      send({kind: 'pong'});
      return;
    }
    if (message.kind === 'stop') {
      closeSocket();
    }
    onInstruction(message);
  }

  /** Closes the socket for good, unless `openSocket` opens another one. */
  function closeSocket() {
    clearTimeout(silenceTimer);
    clearTimeout(retryTimer);
    if (socket !== null) {
      // A lost one can take a minute to close: nothing it says counts anymore
      socket.onclose = null;
      socket.onmessage = null;
      socket.close();
      socket = null;
    }
  }

  function reopenSocketLater() {
    closeSocket();
    const delay = RETRY_DELAYS_MS[Math.min(consecutiveFailures, RETRY_DELAYS_MS.length - 1)];
    consecutiveFailures += 1;
    retryTimer = setTimeout(openSocket, delay);
  }

  function restartSilenceTimer() {
    clearTimeout(silenceTimer);
    silenceTimer = setTimeout(reopenSocketLater, SILENCE_TIMEOUT_MS);
  }

  function send(report: TvReport) {
    if (socket?.readyState === WebSocket.OPEN) {
      socket.send(JSON.stringify(report));
    }
  }

  openSocket();
  return {send, close: closeSocket};
}
