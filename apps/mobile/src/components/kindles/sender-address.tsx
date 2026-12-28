import {setStringAsync} from 'expo-clipboard';
import {SymbolView} from 'expo-symbols';
import {useState} from 'react';
import {useTranslation} from 'react-i18next';
import {Pressable, Text, View} from 'react-native';
import {useCSSVariable} from 'uniwind';

/** The Sender Address, for the User to approve on Amazon, with a button that copies it. */
export function SenderAddress({address}: {address: string}) {
  const {t} = useTranslation('core');
  const mutedForeground = useCSSVariable('--color-muted-foreground');
  const [isCopied, setIsCopied] = useState(false);
  return (
    <View className="flex-row items-center rounded-control border border-border bg-background pl-3">
      <Text selectable className="flex-1 py-2 text-base font-semibold text-foreground">
        {address}
      </Text>
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={
          isCopied ? t($ => $.core.kindles.copied) : t($ => $.core.kindles.copyAddress)
        }
        onPress={() => {
          void setStringAsync(address).then(setIsCopied);
        }}
        className="size-touch-target items-center justify-center rounded-control active:bg-pressed focus:border focus:border-ring"
      >
        <SymbolView
          name={
            isCopied
              ? {ios: 'checkmark', android: 'check'}
              : {ios: 'doc.on.doc', android: 'content_copy'}
          }
          tintColor={String(mutedForeground)}
          size={18}
        />
      </Pressable>
    </View>
  );
}
