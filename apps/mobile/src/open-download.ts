/** Downloads, which the phone's browser takes care of: the files of the library, and the app's updates. */
import {useTranslation} from 'react-i18next';
import {Linking} from 'react-native';
import {toast} from 'sonner-native';

/**
 * Returns the function that opens a download's URL in the phone's browser, which downloads it in the
 * background, or shows a toast when no app opens it.
 */
export function useOpenDownload(): (url: string) => void {
  const {t} = useTranslation('core');
  return url => {
    Linking.openURL(url).catch(() => {
      toast.error(t($ => $.core.downloads.failed));
    });
  };
}
