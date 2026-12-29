// @vitest-environment jsdom
import {type QueryClient, QueryClientProvider} from '@tanstack/react-query';
import {client, type Download, type Kindle, type Kindles} from '@watchclub/api';
import {act} from 'react';
import {createRoot, type Root} from 'react-dom/client';
import {I18nextProvider} from 'react-i18next';
import {afterEach, beforeEach, expect, it, vi} from 'vitest';
import {type BookFile, type ReadBook, useReadBook} from '../../src/kindles/read-book';
import {createI18n} from '../../src/l10n';
import {createQueryClient} from '../../src/query-client';

client.setConfig({baseUrl: 'https://watchclub.example.com'});

const SENDER_ADDRESS = 'books@watchclub.example';
const KINDLE: Kindle = {id: 'kindle', name: 'Kindle', address: 'ada@kindle.com'};
const SCRIBE: Kindle = {id: 'scribe', name: 'Scribe', address: 'ada_2@kindle.com'};

// biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
const EPUB: Download = {
  kind: 'ebook',
  media_file_id: 'epub',
  parts: [],
  file_name: 'Example Book.epub',
  format: 'epub',
  kindle_refusal: null,
  size: 1_300_000,
  download_url: '/api/media-files/epub/download?token=abc',
};
const PDF: Download = {...EPUB, media_file_id: 'pdf', format: 'pdf'};
const AZW3: Download = {
  ...EPUB,
  media_file_id: 'azw3',
  format: 'azw3',
  kindle_refusal: 'unsupported_format',
};
const LARGE_EPUB: Download = {...EPUB, media_file_id: 'large', kindle_refusal: 'too_large'};
// biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case

/** The API's answer to the sending of a file, which the test gives when it wants. */
interface SendingRequest {
  /** Its path and its body */
  sent: string;
  answer: (response: Response) => void;
}

let downloads: Download[];
let kindles: Kindles;
let sendingRequests: SendingRequest[];
/** The content of the pop-up */
let readBook: ReadBook;

let queryClient: QueryClient;
let root: Root;

/** The pop-up, which draws nothing. */
function PopUp() {
  readBook = useReadBook('ebook');
  return null;
}

async function answerRequest(request: Request): Promise<Response> {
  const {pathname} = new URL(request.url);
  if (pathname === '/api/media/ebook/downloads') {
    return Response.json(downloads);
  }
  if (pathname === '/api/me/kindles') {
    return Response.json(kindles);
  }
  const body = await request.text();
  return new Promise(answer => {
    sendingRequests.push({sent: `${pathname} ${body}`, answer});
  });
}

/** Opens the pop-up, and waits for the files. */
async function openPopUp() {
  await act(() => {
    root.render(
      <QueryClientProvider client={queryClient}>
        <I18nextProvider i18n={createI18n('en-US')}>
          <PopUp />
        </I18nextProvider>
      </QueryClientProvider>,
    );
  });
  await act(() =>
    vi.waitFor(() => {
      expect(readBook.status).not.toBe('loading');
    }),
  );
}

/** Returns a file of the pop-up, by its format. */
function shownFile(format: string): BookFile {
  const file =
    readBook.status === 'files' ? readBook.files.find(each => each.name === format) : undefined;
  if (file === undefined) {
    throw new Error(`the pop-up shows no ${format}`);
  }
  return file;
}

/** Presses Send to Kindle, and picks the Kindle when it asks which. */
async function pressSend(format: string, kindleName?: string) {
  const press = shownFile(format).kindleAction?.press;
  await act(async () => {
    if (press?.kind === 'send') {
      press.send();
    } else {
      press?.kindles.find(({name}) => name === kindleName)?.send();
    }
    // The request leaves after the state that shows it's being sent
    await Promise.resolve();
  });
}

/** Answers the sending that has been waiting the longest. */
async function answerSending(response: Response) {
  await act(async () => {
    await vi.waitFor(() => {
      expect(sendingRequests).not.toHaveLength(0);
    });
    sendingRequests.shift()?.answer(response);
  });
  await act(
    () =>
      new Promise<void>(resolve => {
        setTimeout(resolve);
      }),
  );
}

function failure(status: number, code: string): Response {
  return Response.json({code, message: 'It failed'}, {status});
}

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.stubGlobal('fetch', answerRequest);
  downloads = [EPUB];
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  kindles = {sender_address: SENDER_ADDRESS, kindles: [KINDLE]};
  sendingRequests = [];
  queryClient = createQueryClient();
  root = createRoot(document.createElement('div'));
});

afterEach(async () => {
  await act(() => {
    root.unmount();
  });
  queryClient.clear();
  vi.unstubAllGlobals();
});

it('sends a file to the only Kindle, then gives the address to check', async () => {
  await openPopUp();
  expect(shownFile('EPUB').kindleAction?.label).toBe('Send to Kindle');
  expect(readBook).toMatchObject({sentFrom: null});

  await pressSend('EPUB');
  expect(shownFile('EPUB').kindleAction).toMatchObject({status: 'sending', press: null});
  expect(sendingRequests[0]?.sent).toBe('/api/me/kindles/kindle/books {"media_file_id":"epub"}');

  await answerSending(new Response(null, {status: 204}));
  expect(shownFile('EPUB').kindleAction).toMatchObject({status: 'sent', label: 'Sent'});
  expect(readBook).toMatchObject({sentFrom: SENDER_ADDRESS});
});

it('asks which Kindle when the User has several', async () => {
  kindles.kindles = [KINDLE, SCRIBE];
  await openPopUp();

  await pressSend('EPUB', 'Scribe');

  expect(sendingRequests.map(({sent}) => sent)).toEqual([
    '/api/me/kindles/scribe/books {"media_file_id":"epub"}',
  ]);
});

it('sends a file while another one is being sent', async () => {
  downloads = [EPUB, PDF];
  await openPopUp();

  await pressSend('EPUB');
  await pressSend('PDF');
  await answerSending(failure(502, 'mail_server_failed'));
  await answerSending(new Response(null, {status: 204}));

  expect(shownFile('EPUB').kindleAction).toMatchObject({
    status: 'ready',
    failure: "We couldn't send this book. Try again in a moment.",
  });
  expect(shownFile('PDF').kindleAction).toMatchObject({status: 'sent', failure: null});
});

it('connects a Kindle first without one, then sends the file that was pressed', async () => {
  downloads = [EPUB, PDF];
  kindles.kindles = [];
  await openPopUp();

  await pressSend('PDF');
  if (readBook.status !== 'connecting') {
    throw new Error(`the pop-up shows ${readBook.status}`);
  }
  expect(readBook.senderAddress).toBe(SENDER_ADDRESS);
  const {sendTo} = readBook;
  await act(() => {
    sendTo(KINDLE);
  });

  expect(shownFile('PDF').kindleAction?.status).toBe('sending');
  await answerSending(failure(422, 'too_large'));
  expect(shownFile('PDF').kindleAction?.failure).toBe('This file is too big to send to a Kindle.');
});

it('goes back to the files without connecting a Kindle', async () => {
  kindles.kindles = [];
  await openPopUp();
  await pressSend('EPUB');

  await act(() => {
    if (readBook.status === 'connecting') {
      readBook.goBack();
    }
  });

  expect(readBook.status).toBe('files');
  expect(sendingRequests).toHaveLength(0);
});

it("only downloads the files that Kindles don't take, and says why", async () => {
  downloads = [AZW3, LARGE_EPUB];
  await openPopUp();

  expect(shownFile('AZW3')).toMatchObject({
    kindleAction: null,
    kindleRefusal: "AZW3 files can't be sent to a Kindle.",
    url: 'https://watchclub.example.com/api/media-files/epub/download?token=abc',
  });
  expect(shownFile('EPUB')).toMatchObject({
    kindleAction: null,
    kindleRefusal: 'This file is too big to send to a Kindle.',
  });
});

it('only downloads without a Mail Server, and says nothing of Kindles', async () => {
  downloads = [EPUB, AZW3];
  kindles.sender_address = null;
  await openPopUp();

  expect(shownFile('EPUB')).toMatchObject({kindleAction: null, kindleRefusal: null});
  expect(shownFile('AZW3')).toMatchObject({kindleAction: null, kindleRefusal: null});
});

it('says when the Book is no longer in the Library', async () => {
  vi.stubGlobal('fetch', async (request: Request) =>
    request.url.endsWith('/downloads') ? failure(404, 'not_in_library') : answerRequest(request),
  );
  await openPopUp();

  expect(readBook).toMatchObject({
    status: 'failed',
    message: "We couldn't find this book's files.",
  });
});
