/**
 * The host's Mail Server, as far as WatchClub knows: it signs anyone in, and keeps the emails it gets
 * rather than send them. It speaks just enough SMTP for that, without encryption.
 */
import {createServer, type Socket} from 'node:net';
import {createInterface} from 'node:readline';

/** An email that the Mail Server got. */
export interface ReceivedEmail {
  from: string;
  to: string;
  /** The name of the file it carries */
  fileName: string;
}

/** A Mail Server that listens on this machine. */
export interface FakeMailServer {
  port: number;
  /** The emails it got, the oldest first */
  emails: readonly ReceivedEmail[];
  stop: () => void;
}

/** Starts a Mail Server on a free port, and resolves once it listens. */
export async function startFakeMailServer(): Promise<FakeMailServer> {
  const emails: ReceivedEmail[] = [];
  const server = createServer(socket => {
    receiveEmails(socket, email => {
      emails.push(email);
    }).catch(() => {
      // WatchClub left without a goodbye
      socket.destroy();
    });
  });
  await new Promise<void>((resolve, reject) => {
    server.once('error', reject);
    server.listen(0, '127.0.0.1', resolve);
  });

  const address = server.address();
  if (address === null || typeof address === 'string') {
    throw new Error('the fake Mail Server listens on no port');
  }
  return {
    port: address.port,
    emails,
    stop: () => {
      server.close();
    },
  };
}

/** Answers the commands of a connection until it closes, and passes on each email it gets. */
async function receiveEmails(
  socket: Socket,
  onReceived: (email: ReceivedEmail) => void,
): Promise<void> {
  const reply = (line: string) => {
    socket.write(`${line}\r\n`);
  };
  let from = '';
  let to = '';
  /** The lines of the email being received, or null between two */
  let textLines: string[] | null = null;

  reply('220 mail.example ready');
  for await (const line of createInterface({input: socket, crlfDelay: Number.POSITIVE_INFINITY})) {
    if (textLines !== null) {
      if (line === '.') {
        onReceived({from, to, fileName: attachedFileName(textLines)});
        textLines = null;
        reply('250 Queued');
      } else {
        textLines.push(line);
      }
      continue;
    }

    const address = /<(.*)>/.exec(line)?.[1] ?? '';
    switch (line.split(/[ :]/)[0]) {
      case 'EHLO':
        reply('250-mail.example');
        reply('250 AUTH PLAIN');
        break;
      case 'AUTH':
        reply('235 Signed in');
        break;
      case 'MAIL':
        from = address;
        reply('250 OK');
        break;
      case 'RCPT':
        to = address;
        reply('250 OK');
        break;
      case 'DATA':
        textLines = [];
        reply('354 Go on');
        break;
      case 'QUIT':
        reply('221 Bye');
        socket.end();
        break;
      default:
        reply('250 OK');
    }
  }
}

/** Returns the name of the file that an email carries, from its lines. */
function attachedFileName(lines: readonly string[]): string {
  // A long name comes as `filename*0`
  const name = /filename(?:\*0)?="(.*)"/.exec(lines.join('\n'))?.[1];
  if (name === undefined) {
    throw new Error('the email carries no file');
  }
  return name;
}
