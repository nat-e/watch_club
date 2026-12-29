import {useQuery} from '@tanstack/react-query';
import {kindlesQuery} from '@watchclub/core/kindles/kindles';
import {useNavigation} from 'expo-router';
import {useTranslation} from 'react-i18next';
import {KindleSetup} from '@/components/kindles/kindle-setup';

/** The steps that connect a Kindle, with its name. It goes back to Settings once it's connected. */
export default function AddKindle() {
  const {t} = useTranslation('core');
  const navigation = useNavigation();
  const {data} = useQuery(kindlesQuery);
  // Settings only leads here once it knows it
  const senderAddress = data?.sender_address ?? null;
  if (senderAddress === null) {
    return null;
  }

  return (
    <KindleSetup
      senderAddress={senderAddress}
      submitLabel={t($ => $.core.kindles.connect)}
      asksName
      onConnected={() => {
        // Unless the User already left
        if (navigation.isFocused()) {
          navigation.goBack();
        }
      }}
    />
  );
}
