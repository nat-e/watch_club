import {useTranslation} from 'react-i18next';
import {toast} from 'sonner';

/**
 * Returns the function that copies a text the User takes elsewhere, such as an Invitation's link, and
 * resolves to whether it did. When the browser doesn't let the page copy, such as on an address
 * without HTTPS, a toast shows the text to copy by hand instead. A text that's still on its way from
 * the API is copied once it arrives; when it doesn't, the function throws why.
 */
export function useCopyText(): (text: string | Promise<string>) => Promise<boolean> {
  const {t} = useTranslation('web');
  return async text => {
    try {
      // A clipboard item that waits for the text, rather than `writeText` once it arrives, which
      // Safari refuses then: the click that copies it is over
      await navigator.clipboard.write([new ClipboardItem({'text/plain': Promise.resolve(text)})]);
      return true;
    } catch {
      // Throws the API's failure, when it's why the text couldn't be copied
      const textToCopy = await text;
      toast.error(
        t($ => $.web.copyText.failed),
        {
          description: textToCopy,
          duration: Number.POSITIVE_INFINITY,
          closeButton: true,
        },
      );
      return false;
    }
  };
}
