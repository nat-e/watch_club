/**
 * The connection of a Screen to the server, a TV's or a web Player's, which opens again by itself when
 * it's lost.
 */
import {keepConnected} from '@watchclub/core/keep-connected';

/** A connection to the server, until it says `stop` or `close` ends it. */
export interface ScreenConnection<Report> {
  /** Sends the report, or drops it while the connection is lost */
  send: (report: Report) => void;
  close: () => void;
}

/** What the server says to a Screen, among its messages: all but those the connection handles itself. */
export type Instruction<Message extends {kind: string}> = Exclude<Message, {kind: 'ping' | 'stop'}>;

/** The answer to a ping, from any Screen. */
interface Pong {
  kind: 'pong';
}

/** A Screen's side of its connection. */
interface ScreenListener<Message extends {kind: string}> {
  /** Runs each time the connection opens, when the server may know nothing of the Screen */
  onConnected?: () => void;
  onInstruction: (instruction: Instruction<Message>) => void;
  /** Runs once the server said `stop`: the connection is closed for good */
  onStopped: () => void;
}

/**
 * Connects to the socket at this path of the Instance, such as `/api/tv?token=…`, and hands over what
 * the server says. It answers the pings by itself, and opens again when it's lost, but never after a
 * `stop`.
 */
export function connectScreen<Message extends {kind: string}, Report>(
  origin: string,
  path: string,
  {onConnected, onInstruction, onStopped}: ScreenListener<Message>,
): ScreenConnection<Report> {
  const url = `${origin.replace(/^http/, 'ws')}${path}`;
  let socket: WebSocket | null = null;

  const close = keepConnected(({onHeard, onLost}) => {
    const openedSocket = new WebSocket(url);
    openedSocket.onopen = () => {
      onConnected?.();
    };
    openedSocket.onclose = onLost;
    openedSocket.onmessage = event => {
      onHeard();
      // biome-ignore lint/nursery/noUnsafeTypeAssertion: the server sends the messages its OpenAPI document describes
      handleMessage(JSON.parse(String(event.data)) as Message);
    };
    socket = openedSocket;
    return () => {
      // A lost one can take a minute to close: nothing it says counts anymore
      openedSocket.onopen = null;
      openedSocket.onclose = null;
      openedSocket.onmessage = null;
      openedSocket.close();
    };
  });

  function handleMessage(message: Message) {
    if (isInstruction(message)) {
      onInstruction(message);
    } else if (message.kind === 'stop') {
      close();
      onStopped();
    } else {
      send({kind: 'pong'});
    }
  }

  function send(report: Report | Pong) {
    if (socket?.readyState === WebSocket.OPEN) {
      socket.send(JSON.stringify(report));
    }
  }

  return {send, close};
}

function isInstruction<Message extends {kind: string}>(
  message: Message,
): message is Instruction<Message> {
  return message.kind !== 'ping' && message.kind !== 'stop';
}
