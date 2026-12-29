import type {Kindle} from '@watchclub/api';
import {useConnectKindleFormOptions} from '@watchclub/core/kindles/kindles';
import {useHeaderHeight} from 'expo-router/react-navigation';
import {type ReactNode, useRef} from 'react';
import {Trans, useTranslation} from 'react-i18next';
import {
  KeyboardAvoidingView,
  Linking,
  Platform,
  Pressable,
  ScrollView,
  Text,
  View,
} from 'react-native';
import {deviceAmazonStore} from '@/amazon-store';
import {useAppForm} from '@/components/forms/form';
import type {FocusableField} from '@/components/forms/text-field';
import {Host} from '@/components/host';
import {SenderAddress} from '@/components/kindles/sender-address';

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
  const headerHeight = useHeaderHeight();
  const form = useAppForm(useConnectKindleFormOptions(onConnected));
  const store = deviceAmazonStore();
  // The keyboard's next key moves from the address to the name
  const nameInput = useRef<FocusableField>(null);
  const submit = () => {
    void form.handleSubmit();
  };

  return (
    // Android resizes the screen for the keyboard itself
    <KeyboardAvoidingView
      behavior={Platform.OS === 'ios' ? 'padding' : undefined}
      keyboardVerticalOffset={headerHeight}
      className="flex-1"
    >
      <ScrollView
        contentInsetAdjustmentBehavior="automatic"
        keyboardShouldPersistTaps="handled"
        // As wide as a phone at most, in the middle of a tablet
        contentContainerClassName="mx-auto w-full max-w-xl gap-6 p-4"
      >
        <Step number={1} title={t($ => $.core.kindles.approveTitle)}>
          <Text className="text-base text-muted-foreground">
            <Trans
              t={t}
              i18nKey={$ => $.core.kindles.approve}
              components={{b: <Text className="font-semibold text-foreground" />}}
            />
          </Text>
          <SenderAddress address={senderAddress} />
          <Pressable
            accessibilityRole="link"
            onPress={() => {
              void Linking.openURL(store.kindleSettingsUrl);
            }}
            className="min-h-touch-target items-center justify-center rounded-control border border-border bg-secondary px-4 active:bg-pressed focus:border-ring"
          >
            <Text className="text-base font-semibold text-foreground">
              {t($ => $.core.kindles.openStore, {store: store.name})}
            </Text>
          </Pressable>
        </Step>
        <Step number={2} title={t($ => $.core.kindles.giveAddressTitle)}>
          <Host matchContents={{vertical: true}}>
            <form.Field name="address">
              {field => (
                <field.TextField
                  label={t($ => $.core.kindles.address)}
                  hint={t($ => $.core.kindles.addressHint)}
                  placeholder={t($ => $.core.kindles.addressPlaceholder)}
                  purpose="email"
                  returnKeyType={asksName ? 'next' : 'go'}
                  onSubmitEditing={() => {
                    if (asksName) {
                      nameInput.current?.focus();
                    } else {
                      submit();
                    }
                  }}
                />
              )}
            </form.Field>
          </Host>
          {asksName && (
            <Host matchContents={{vertical: true}}>
              <form.Field name="name">
                {field => (
                  <field.TextField
                    ref={nameInput}
                    label={t($ => $.core.kindles.name)}
                    placeholder={t($ => $.core.kindles.namePlaceholder)}
                    purpose="text"
                    returnKeyType="go"
                    onSubmitEditing={submit}
                  />
                )}
              </form.Field>
            </Host>
          )}
        </Step>
        <form.AppForm>
          <Host matchContents={{vertical: true}}>
            <form.SubmitButton>{submitLabel}</form.SubmitButton>
          </Host>
          <Host matchContents={{vertical: true}}>
            <form.FormFeedback />
          </Host>
        </form.AppForm>
      </ScrollView>
    </KeyboardAvoidingView>
  );
}

/** A numbered step, with its title. */
function Step({number, title, children}: {number: number; title: string; children: ReactNode}) {
  return (
    <View className="gap-3">
      <View className="flex-row items-center gap-3">
        <View
          accessibilityElementsHidden
          importantForAccessibility="no-hide-descendants"
          className="size-6 items-center justify-center rounded-full border border-border"
        >
          <Text className="text-xs font-semibold text-foreground">{number}</Text>
        </View>
        <Text accessibilityRole="header" className="shrink text-lg font-semibold text-foreground">
          {title}
        </Text>
      </View>
      {children}
    </View>
  );
}
