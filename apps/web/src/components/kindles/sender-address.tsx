import {CheckIcon, CopyIcon} from 'lucide-react';
import {useState} from 'react';
import {useTranslation} from 'react-i18next';
import {Button} from '@/components/ui/button';
import {useCopyText} from '@/lib/copy-text';

/** The Sender Address, for the User to approve on Amazon, with a button that copies it. */
export function SenderAddress({address}: {address: string}) {
  const {t} = useTranslation('core');
  const copyText = useCopyText();
  const [isCopied, setIsCopied] = useState(false);
  return (
    <div className="flex items-center gap-2 rounded-control border bg-background py-1 pr-1 pl-3">
      <span className="min-w-0 flex-1 font-semibold wrap-anywhere select-all">{address}</span>
      <Button
        variant="ghost"
        size="icon-sm"
        aria-label={isCopied ? t($ => $.core.kindles.copied) : t($ => $.core.kindles.copyAddress)}
        onClick={() => {
          void copyText(address).then(setIsCopied);
        }}
      >
        {isCopied ? <CheckIcon /> : <CopyIcon />}
      </Button>
    </div>
  );
}
