/** The TV's connection to the server, which opens again by itself when it's lost. */
import type {TvMessage, TvReport} from '@watchclub/api';
import {keepConnected} from '@watchclub/core/keep-connected';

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

  const close = keepConnected(({onHeard, onLost}) => {
    const openedSocket = new WebSocket(url);
    openedSocket.onclose = onLost;
    openedSocket.onmessage = event => {
      onHeard();
      // biome-ignore lint/nursery/noUnsafeTypeAssertion: the server sends the messages its OpenAPI document describes
      handleMessage(JSON.parse(String(event.data)) as TvMessage);
    };
    socket = openedSocket;
    return () => {
      // A lost one can take a minute to close: nothing it says counts anymore
      openedSocket.onclose = null;
      openedSocket.onmessage = null;
      openedSocket.close();
    };
  });

  function handleMessage(message: TvMessage) {
    if (message.kind === 'ping') {
      send({kind: 'pong'});
      return;
    }
    if (message.kind === 'stop') {
      close();
    }
    onInstruction(message);
  }

  function send(report: TvReport) {
    if (socket?.readyState === WebSocket.OPEN) {
      socket.send(JSON.stringify(report));
    }
  }

  return {send, close};
}
