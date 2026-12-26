import {useTranslation} from 'react-i18next';
import {Button} from '@/components/ui/button';

/**
 * The message in place of a page that failed to load, as when the server is down: "Something went
 * wrong", unless `message` says more.
 */
export function SomethingWentWrong({message}: {message?: string}) {
  const {t} = useTranslation('core');
  return (
    <p role="alert" className="p-6 text-destructive">
      {message ?? t($ => $.core.errors.somethingWentWrong)}
    </p>
  );
}

/**
 * The message in place of a section that failed to load, with a button that loads it again. A
 * section without a heading says what failed in `message`.
 */
export function SectionFailed({message, retry}: {message?: string; retry: () => void}) {
  const {t} = useTranslation('core');
  return (
    <div className="flex flex-col items-start gap-2">
      <SomethingWentWrong message={message} />
      <Button variant="secondary" onClick={retry}>
        {t($ => $.core.controls.tryAgain)}
      </Button>
    </div>
  );
}
