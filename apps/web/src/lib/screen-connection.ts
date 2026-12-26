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

/** The messages of any Screen that the connection takes care of itself. */
interface Ping {
  kind: 'ping';
}
interface Pong {
  kind: 'pong';
}

/** A Screen's side of its connection. */
interface ScreenListener<Instruction> {
  /** Called each time the connection opens, when the server knows nothing of the Screen */
  onConnected?: () => void;
  /** Takes what the server says, but its pings */
  onInstruction: (instruction: Instruction) => void;
}

/**
 * Connects to the socket at this path of the Instance, such as `/api/tv?token=…`, and hands over what
 * the server says. When the connection is lost, it opens again. After a `stop`, it never does.
 */
export function connectScreen<Instruction extends {kind: string}, Report>(
  origin: string,
  path: string,
  {onConnected, onInstruction}: ScreenListener<Instruction>,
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
      handleMessage(JSON.parse(String(event.data)) as Instruction | Ping);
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

  function handleMessage(message: Instruction | Ping) {
    if (isPing(message)) {
      send({kind: 'pong'});
      return;
    }
    if (message.kind === 'stop') {
      close();
    }
    onInstruction(message);
  }

  function send(report: Report | Pong) {
    if (socket?.readyState === WebSocket.OPEN) {
      socket.send(JSON.stringify(report));
    }
  }

  return {send, close};
}

function isPing<Instruction extends {kind: string}>(message: Instruction | Ping): message is Ping {
  return message.kind === 'ping';
}
