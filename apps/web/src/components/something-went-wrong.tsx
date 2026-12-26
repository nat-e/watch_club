import {useTranslation} from 'react-i18next';
import {Button} from '@/components/ui/button';

/** The message in place of a page that failed to load, as when the server is down. */
export function SomethingWentWrong() {
  const {t} = useTranslation('core');
  return (
    <p role="alert" className="p-6 text-destructive">
      {t($ => $.core.errors.somethingWentWrong)}
    </p>
  );
}

/** The message in place of a section that failed to load, with a button that loads it again. */
export function SectionFailed({retry}: {retry: () => void}) {
  const {t} = useTranslation('core');
  return (
    <div className="flex flex-col items-start gap-2">
      <SomethingWentWrong />
      <Button variant="secondary" onClick={retry}>
        {t($ => $.core.controls.tryAgain)}
      </Button>
    </div>
  );
}
