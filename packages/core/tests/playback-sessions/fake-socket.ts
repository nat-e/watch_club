import type {ScreenMessage, ScreenReport} from '@watchclub/api';

/** The server's end of a socket that a Screen opened. A test puts it in place of `WebSocket`. */
export class FakeSocket {
  static readonly OPEN = 1;
  /** Those that the Screens opened since the test started, in order */
  static readonly opened: FakeSocket[] = [];

  readyState = 0;
  // biome-ignore-start lint/style/useReadonlyClassProperties: the connection sets them
  onopen: (() => void) | null = null;
  onmessage: ((event: {data: string}) => void) | null = null;
  onclose: (() => void) | null = null;
  // biome-ignore-end lint/style/useReadonlyClassProperties: the connection sets them
  readonly reports: ScreenReport[] = [];

  constructor(readonly url: string) {
    FakeSocket.opened.push(this);
  }

  /** Returns the last one that a Screen opened. */
  static last(): FakeSocket {
    const socket = FakeSocket.opened[FakeSocket.opened.length - 1];
    if (socket === undefined) {
      throw new Error('the Screen opened no socket');
    }
    return socket;
  }

  send(report: string) {
    this.reports.push(JSON.parse(report));
  }

  close() {
    this.readyState = 3;
  }

  /** Takes the connection. */
  open() {
    this.readyState = FakeSocket.OPEN;
    this.onopen?.();
  }

  /** Loses the connection, as when the server restarts. */
  drop() {
    this.readyState = 3;
    this.onclose?.();
  }

  say(message: ScreenMessage) {
    this.onmessage?.({data: JSON.stringify(message)});
  }
}
