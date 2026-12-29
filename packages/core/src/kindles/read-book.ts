/**
 * The pop-up that Read, a Book's main button, opens: the Book's files, each to send to a Kindle or to
 * download. A User without a Kindle connects one there, and the file they pressed leaves at once.
 */
import {mutationOptions, useMutation, useQuery} from '@tanstack/react-query';
import * as api from '@watchclub/api';
import type {TFunction} from 'i18next';
import {useState} from 'react';
import {useTranslation} from 'react-i18next';
import {type DownloadOption, downloadOption, downloadsQuery} from '../library/downloads';
import {kindlesQuery} from './kindles';

/** The content of the pop-up of Read: the Book's files, or how to connect a Kindle first. */
export type ReadBook =
  | BookFilesView
  /** The User has no Kindle yet: the pressed file leaves once they connect one */
  | {
      status: 'connecting';
      senderAddress: string;
      sendTo: (kindle: api.Kindle) => void;
      goBack: () => void;
    };

/** The Book's files, once they load. */
export type BookFilesView =
  | {status: 'loading'}
  | {status: 'failed'; message: string; retry: () => void}
  | {
      status: 'files';
      files: BookFile[];
      /** The Sender Address once a file was sent, for the User to check on Amazon, else null */
      sentFrom: string | null;
    };

/** A file of a Book: Send to Kindle is its main action, or Download when it can't be sent. */
export interface BookFile extends DownloadOption {
  /** Null when the file can't be sent */
  kindleAction: KindleAction | null;
  /** The reason Kindles don't take the file, or null when they do, or when nothing can be sent */
  kindleRefusal: string | null;
}

/** The button that sends a file to a Kindle. */
export interface KindleAction {
  status: SendingStatus;
  /** "Send to Kindle", or "Sent" */
  label: string;
  /** Null while the file is being sent, when another press does nothing */
  press: KindlePress | null;
  /** The reason the last press sent nothing, or null */
  failure: string | null;
}

/** The effect of a press on Send to Kindle. */
export type KindlePress =
  | {kind: 'send'; send: () => void}
  /** The User has several Kindles: a menu asks which one */
  | {kind: 'choose'; kindles: KindleChoice[]};

/** A Kindle in the menu of Send to Kindle. */
export interface KindleChoice {
  id: string;
  name: string;
  send: () => void;
}

/** The progress of the sending of a file: Amazon never tells whether it then arrived. */
type SendingStatus = 'ready' | 'sending' | 'sent';

/** The last sending of a file. */
interface Sending {
  status: SendingStatus;
  failure: string | null;
}

const NOT_SENT: Sending = {status: 'ready', failure: null};

/** The longest that the server takes to send a Book, 5 minutes, and a margin for its answer */
const SEND_TIMEOUT_MS = 5.5 * 60_000;

/**
 * Returns what the pop-up of Read shows of the Book whose Ebook is this Media. It asks for the files
 * each time it opens, as an import can change them.
 */
export function useReadBook(mediaId: string): ReadBook {
  const {t, i18n} = useTranslation('core');
  const downloads = useQuery({...downloadsQuery(mediaId), staleTime: 0, gcTime: 0});
  const kindles = useQuery(kindlesQuery);
  const sendBook = useMutation(sendBookMutation);
  const [sendingByFile, setSendingByFile] = useState<ReadonlyMap<string, Sending>>(new Map());
  // The file to send once the User connected a Kindle
  const [waitingFileId, setWaitingFileId] = useState<string | null>(null);

  if (downloads.data === undefined || kindles.data === undefined) {
    const error = downloads.error ?? kindles.error;
    return error === null
      ? {status: 'loading'}
      : {
          status: 'failed',
          message: loadFailureMessage(error, t),
          retry: () => {
            void downloads.refetch();
            void kindles.refetch();
          },
        };
  }

  const send = async (mediaFileId: string, kindleId: string) => {
    const setSending = (sending: Sending) => {
      setSendingByFile(last => new Map(last).set(mediaFileId, sending));
    };
    setSending({status: 'sending', failure: null});
    try {
      // Awaits its own result: the mutation's callbacks would only run for the last of two files
      await sendBook.mutateAsync({mediaFileId, kindleId});
    } catch (error) {
      setSending({status: 'ready', failure: sendFailureMessage(error, t)});
      return;
    }
    setSending({status: 'sent', failure: null});
  };

  const {sender_address: senderAddress, kindles: ownKindles} = kindles.data;
  if (waitingFileId !== null && senderAddress !== null) {
    return {
      status: 'connecting',
      senderAddress,
      sendTo: kindle => {
        setWaitingFileId(null);
        void send(waitingFileId, kindle.id);
      },
      goBack: () => {
        setWaitingFileId(null);
      },
    };
  }

  const pressOf = (mediaFileId: string): KindlePress => {
    const [first, ...others] = ownKindles;
    if (others.length > 0) {
      return {
        kind: 'choose',
        kindles: ownKindles.map(({id, name}) => ({
          id,
          name,
          send: () => {
            void send(mediaFileId, id);
          },
        })),
      };
    }
    return {
      kind: 'send',
      send: () => {
        if (first === undefined) {
          setWaitingFileId(mediaFileId);
        } else {
          void send(mediaFileId, first.id);
        }
      },
    };
  };

  // A Book only has ebooks
  const ebooks = downloads.data.filter(download => download.kind === 'ebook');
  const files = ebooks.map((ebook): BookFile => {
    const option = downloadOption(ebook, i18n.language, t);
    if (senderAddress === null) {
      return {...option, kindleAction: null, kindleRefusal: null};
    }
    if (ebook.kindle_refusal !== null) {
      const kindleRefusal = refusalMessage(ebook.kindle_refusal, option, t);
      return {...option, kindleAction: null, kindleRefusal};
    }

    const {status, failure} = sendingByFile.get(option.mediaFileId) ?? NOT_SENT;
    const label = status === 'sent' ? t($ => $.core.kindles.sent) : t($ => $.core.kindles.send);
    const press = status === 'sending' ? null : pressOf(option.mediaFileId);
    return {
      ...option,
      kindleAction: {status, label, press, failure},
      kindleRefusal: null,
    };
  });
  const hasSentFile = [...sendingByFile.values()].some(({status}) => status === 'sent');
  return {status: 'files', files, sentFrom: hasSentFile ? senderAddress : null};
}

/** A file, and the Kindle to send it to. */
interface BookSend {
  mediaFileId: string;
  kindleId: string;
}

/**
 * The mutation that sends a file to a Kindle. When it fails, it reloads the User's Kindles: the
 * Kindle or the Mail Server may be gone.
 */
const sendBookMutation = mutationOptions({
  mutationFn: async ({mediaFileId, kindleId}: BookSend) => {
    await api.sendBookToKindle({
      path: {id: kindleId},
      // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
      body: {media_file_id: mediaFileId},
      meta: {timeoutMs: SEND_TIMEOUT_MS},
      throwOnError: true,
    });
  },
  onError: async (_error, _send, _onMutateResult, {client}) => {
    await client.invalidateQueries({queryKey: kindlesQuery.queryKey});
  },
  // Fails at once when the device is offline, rather than send the Book once it's back
  networkMode: 'always',
});

function loadFailureMessage(error: unknown, t: TFunction<'core'>): string {
  return api.hasCode(error, 'not_in_library')
    ? t($ => $.core.read.notFound)
    : t($ => $.core.read.loadFailed);
}

function refusalMessage(
  refusal: api.KindleRefusal,
  {name: format}: DownloadOption,
  t: TFunction<'core'>,
): string {
  switch (refusal) {
    case 'unsupported_format':
      return t($ => $.core.kindles.formatRefused, {format});
    case 'too_large':
      return t($ => $.core.kindles.tooLarge);
  }
}

/** Returns the message that says why a file wasn't sent, from the API's error. */
function sendFailureMessage(error: unknown, t: TFunction<'core'>): string {
  if (api.hasCode(error, 'too_large')) {
    return t($ => $.core.kindles.tooLarge);
  }
  // Anything but a file we don't have is worth trying again
  return api.hasCode(error, 'not_in_library')
    ? t($ => $.core.downloads.notFound)
    : t($ => $.core.kindles.sendFailed);
}
