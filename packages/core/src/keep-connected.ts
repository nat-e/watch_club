/**
 * Keeps a connection to the server open, whichever way it goes: the apps' stream of changes, and a
 * Screen's socket. Without React, as the TV's code uses it too.
 */

/**
 * The time without a word from the server, not even a ping, after which a connection counts as lost.
 * Twice the 15 seconds between two pings, so one lost ping doesn't end it.
 */
const SILENCE_TIMEOUT_MS = 30_000;

/** The time to wait before opening the connection again, after each failure in a row. */
const RETRY_DELAYS_MS = [1_000, 2_000, 5_000, 15_000, 30_000];

/** What a connection says of itself while it's open. */
export interface ConnectionListener {
  /** The server said something, even that it's still there */
  onHeard: () => void;
  onLost: () => void;
}

/**
 * Opens a connection, and opens it again when it's lost or falls silent, after a while that grows
 * with each failure in a row. `open` returns the function that closes it, after which it says nothing
 * more to its listener. Returns the function that closes it for good.
 */
export function keepConnected(open: (listener: ConnectionListener) => () => void): () => void {
  let close: (() => void) | null = null;
  // Until the silence is too long while it's open, or until it opens again while it isn't
  let timer: ReturnType<typeof setTimeout> | undefined;
  let consecutiveFailures = 0;

  function connect() {
    close = open({
      onHeard: () => {
        consecutiveFailures = 0;
        restartSilenceTimer();
      },
      onLost: reconnectLater,
    });
    // From the attempt on, as a server may take it and never answer
    restartSilenceTimer();
  }

  function restartSilenceTimer() {
    clearTimeout(timer);
    timer = setTimeout(reconnectLater, SILENCE_TIMEOUT_MS);
  }

  function reconnectLater() {
    disconnect();
    const delay = RETRY_DELAYS_MS[Math.min(consecutiveFailures, RETRY_DELAYS_MS.length - 1)];
    consecutiveFailures += 1;
    timer = setTimeout(connect, delay);
  }

  function disconnect() {
    clearTimeout(timer);
    close?.();
    close = null;
  }

  connect();
  return disconnect;
}
