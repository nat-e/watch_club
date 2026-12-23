import type {TvMessage, TvReport} from '@watchclub/api';
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest';
import {type Connection, connect, type TvInstruction} from '@/tv/connection';

/** The server's end of a socket that the TV opened. */
class FakeSocket {
  static readonly OPEN = 1;
  static opened: FakeSocket[] = [];

  readyState = 0;
  // biome-ignore-start lint/style/useReadonlyClassProperties: the connection sets them
  onmessage: ((event: {data: string}) => void) | null = null;
  onclose: (() => void) | null = null;
  // biome-ignore-end lint/style/useReadonlyClassProperties: the connection sets them
  readonly reports: TvReport[] = [];

  constructor(readonly url: string) {
    FakeSocket.opened.push(this);
  }

  send(report: string) {
    this.reports.push(JSON.parse(report));
  }

  close() {
    this.readyState = 3;
  }

  say(message: TvMessage) {
    this.readyState = FakeSocket.OPEN;
    this.onmessage?.({data: JSON.stringify(message)});
  }

  /** Loses the connection, as when the server restarts. */
  drop() {
    this.readyState = 3;
    this.onclose?.();
  }
}

const onInstruction = vi.fn<(instruction: TvInstruction) => void>();
let connection: Connection;

beforeEach(() => {
  vi.useFakeTimers();
  onInstruction.mockClear();
  FakeSocket.opened = [];
  vi.stubGlobal('WebSocket', FakeSocket);
  connection = connect('https://watchclub.example.com', 'to/ken', onInstruction);
});

afterEach(() => {
  connection.close();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

/** Returns the last socket the TV opened. */
function lastSocket(): FakeSocket {
  const socket = FakeSocket.opened.at(-1);
  if (socket === undefined) {
    throw new Error('the TV opened no socket');
  }
  return socket;
}

describe('connect', () => {
  it('opens the socket of the Instance with the token', () => {
    expect(lastSocket().url).toBe('wss://watchclub.example.com/api/tv?token=to%2Fken');
  });

  it('answers pings by itself, and hands over the rest', () => {
    lastSocket().say({kind: 'ping'});
    lastSocket().say({kind: 'pause'});

    expect(lastSocket().reports).toEqual([{kind: 'pong'}]);
    expect(onInstruction.mock.calls).toEqual([[{kind: 'pause'}]]);
  });

  it('connects again when it loses the connection, waiting longer each time', () => {
    lastSocket().drop();
    vi.advanceTimersByTime(1_000);
    expect(FakeSocket.opened).toHaveLength(2);

    lastSocket().drop();
    vi.advanceTimersByTime(1_999);
    expect(FakeSocket.opened).toHaveLength(2);
    vi.advanceTimersByTime(1);
    expect(FakeSocket.opened).toHaveLength(3);

    // The server answered, so the next loss is a first one again
    lastSocket().say({kind: 'ping'});
    lastSocket().drop();
    vi.advanceTimersByTime(1_000);
    expect(FakeSocket.opened).toHaveLength(4);
  });

  it('connects again after 30 seconds of silence, and ignores the lost socket', () => {
    const lost = lastSocket();
    lost.say({kind: 'ping'});
    vi.advanceTimersByTime(29_999);
    lost.say({kind: 'ping'});
    vi.advanceTimersByTime(30_000);
    expect(lost.readyState).toBe(3);

    vi.advanceTimersByTime(1_000);
    lost.say({kind: 'pause'});
    lost.drop();
    vi.advanceTimersByTime(5_000);

    expect(FakeSocket.opened).toHaveLength(2);
    expect(onInstruction).not.toHaveBeenCalled();
  });

  it('never connects again once the server said stop', () => {
    const socket = lastSocket();
    socket.say({kind: 'stop'});
    socket.drop();
    vi.advanceTimersByTime(120_000);

    expect(onInstruction).toHaveBeenCalledExactlyOnceWith({kind: 'stop'});
    expect(FakeSocket.opened).toHaveLength(1);
  });

  it('drops the reports made while the connection is lost', () => {
    lastSocket().drop();

    connection.send({kind: 'pong'});

    expect(lastSocket().reports).toEqual([]);
  });
});
