import type {Kindle} from '@watchclub/api';
import {useConnectKindleFormOptions} from '@watchclub/core/kindles/kindles';
import {ExternalLinkIcon} from 'lucide-react';
import type {ReactNode} from 'react';
import {Trans, useTranslation} from 'react-i18next';
import {useAppForm} from '@/components/forms/form';
import {SenderAddress} from '@/components/kindles/sender-address';
import {buttonVariants} from '@/components/ui/button';
import {browserAmazonStore} from '@/lib/amazon-store';

/**
 * The two steps that connect a Kindle, for one trip to Amazon: the User approves the Sender Address
 * there, as Amazon refuses a Book from another one, and copies their Kindle's address.
 */
export function KindleSetup({
  senderAddress,
  submitLabel,
  asksName = false,
  onConnected,
}: {
  senderAddress: string;
  /** The label of the button that connects it, such as "Connect and send" */
  submitLabel: string;
  /** Whether it asks for a name, to tell this Kindle from the others */
  asksName?: boolean;
  onConnected: (kindle: Kindle) => void;
}) {
  const {t} = useTranslation('core');
  const form = useAppForm(useConnectKindleFormOptions(onConnected));
  const store = browserAmazonStore();

  return (
    <form.AppForm>
      <form.Form className="flex flex-col gap-4">
        <ol className="flex flex-col gap-6">
          <Step number={1} title={t($ => $.core.kindles.approveTitle)}>
            <p className="text-muted-foreground">
              <Trans
                t={t}
                i18nKey={$ => $.core.kindles.approve}
                components={{b: <b className="font-semibold text-foreground" />}}
              />
            </p>
            <SenderAddress address={senderAddress} />
            <a
              href={store.kindleSettingsUrl}
              target="_blank"
              rel="noopener noreferrer"
              className={buttonVariants({variant: 'secondary'})}
            >
              {t($ => $.core.kindles.openStore, {store: store.name})}
              <ExternalLinkIcon />
            </a>
          </Step>
          <Step number={2} title={t($ => $.core.kindles.giveAddressTitle)}>
            <form.Field name="address">
              {field => (
                <field.TextField
                  label={t($ => $.core.kindles.address)}
                  hint={t($ => $.core.kindles.addressHint)}
                  placeholder={t($ => $.core.kindles.addressPlaceholder)}
                  type="email"
                  autoComplete="off"
                />
              )}
            </form.Field>
            {asksName && (
              <form.Field name="name">
                {field => (
                  <field.TextField
                    label={t($ => $.core.kindles.name)}
                    placeholder={t($ => $.core.kindles.namePlaceholder)}
                    autoComplete="off"
                  />
                )}
              </form.Field>
            )}
          </Step>
        </ol>
        <form.FormError />
        <form.SubmitButton size="lg" className="w-full">
          {submitLabel}
        </form.SubmitButton>
      </form.Form>
    </form.AppForm>
  );
}

/** A numbered step, with its title. */
function Step({number, title, children}: {number: number; title: string; children: ReactNode}) {
  return (
    <li className="flex gap-3">
      <span
        aria-hidden="true"
        className="grid size-6 shrink-0 place-items-center rounded-full border text-xs font-semibold"
      >
        {number}
      </span>
      <div className="flex min-w-0 flex-1 flex-col gap-3">
        <h3 className="leading-6 font-semibold">{title}</h3>
        {children}
      </div>
    </li>
  );
}
