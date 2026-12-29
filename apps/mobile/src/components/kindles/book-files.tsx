import {MenuView} from '@expo/ui/community/menu';
import type {
  BookFile,
  BookFilesView,
  KindleAction,
  KindleChoice,
} from '@watchclub/core/kindles/read-book';
import {type AndroidSymbol, type SFSymbol, SymbolView} from 'expo-symbols';
import {type ReactNode, useState} from 'react';
import {Trans, useTranslation} from 'react-i18next';
import {
  ActivityIndicator,
  Linking,
  Pressable,
  ScrollView,
  StyleSheet,
  Text,
  View,
} from 'react-native';
import {useCSSVariable} from 'uniwind';
import {deviceAmazonStore} from '@/amazon-store';
import {SenderAddress} from '@/components/kindles/sender-address';
import {StatusScreen} from '@/components/layouts/status-screen';
import {useOpenDownload} from '@/components/library/download-button';
import {FileSummary} from '@/components/library/file-summary';
import {useAnnouncement} from '@/components/text';

/** The size of the symbols, in points */
const SYMBOL_SIZE = 18;

/** The files of a Book, once they load, each to send to a Kindle or to download. */
export function BookFiles({view}: {view: BookFilesView}) {
  const {t} = useTranslation('core');
  switch (view.status) {
    case 'loading':
      return (
        <View className="flex-1 items-center justify-center">
          <ActivityIndicator accessibilityLabel={t($ => $.core.contents.loading)} />
        </View>
      );
    case 'failed':
      return (
        <StatusScreen
          description={view.message}
          actions={[{label: t($ => $.core.controls.tryAgain), onPress: view.retry}]}
        />
      );
    case 'files':
      return (
        <ScrollView
          contentInsetAdjustmentBehavior="automatic"
          className="flex-1"
          // As wide as a phone at most, in the middle of a tablet
          contentContainerClassName="mx-auto w-full max-w-xl gap-related p-4"
        >
          {view.files.map(file => (
            <BookFileCard key={file.mediaFileId} file={file} />
          ))}
          {view.sentFrom !== null && <SentNote senderAddress={view.sentFrom} />}
        </ScrollView>
      );
  }
}

/** A file with its actions, the main one in pink, and why it can't be sent or wasn't. */
function BookFileCard({file}: {file: BookFile}) {
  const {t} = useTranslation('core');
  const openDownload = useOpenDownload();
  const {kindleAction, kindleRefusal} = file;
  const failure = kindleAction?.failure ?? undefined;
  useAnnouncement(failure);

  return (
    <View className="gap-3 rounded-control border border-border px-4 py-3">
      {/* A row, whose width the summary fills */}
      <View className="flex-row">
        <FileSummary details={file} partNames={file.partNames} />
      </View>
      {/* The actions stack when their labels don't fit side by side */}
      <View className="flex-row flex-wrap gap-2">
        {kindleAction !== null && <SendButton action={kindleAction} />}
        <Pressable
          accessibilityRole="link"
          onPress={() => {
            openDownload(file.url);
          }}
          className="grow active:opacity-70"
        >
          <ActionLook
            isMain={kindleAction === null}
            renderSymbol={color => (
              <ActionSymbol name={{ios: 'arrow.down.doc', android: 'file_save'}} color={color} />
            )}
            label={t($ => $.core.downloads.download)}
          />
        </Pressable>
      </View>
      {kindleRefusal !== null && (
        <Text className="text-xs text-muted-foreground">{kindleRefusal}</Text>
      )}
      {failure !== undefined && <Text className="text-sm text-destructive">{failure}</Text>}
    </View>
  );
}

/** Send to Kindle, which opens the platform's own menu when the User has several. */
function SendButton({action}: {action: KindleAction}) {
  const {press} = action;
  const look = (
    <ActionLook
      isMain
      renderSymbol={color => <SendingSymbol status={action.status} color={color} />}
      label={action.label}
    />
  );
  if (press?.kind === 'choose') {
    return <KindleMenu kindles={press.kindles} label={action.label} look={look} />;
  }
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityState={{busy: action.status === 'sending'}}
      onPress={press?.send}
      className="grow active:opacity-70"
    >
      {look}
    </Pressable>
  );
}

/** The button that opens the menu of the User's Kindles, which sends the file to the one picked. */
function KindleMenu({
  kindles,
  label,
  look,
}: {
  kindles: readonly KindleChoice[];
  label: string;
  /** The button's drawing */
  look: ReactNode;
}) {
  // The menu takes the size of what opens it, rather than give it its own: it lies over the button's
  // drawing, whose size the row decides
  const [size, setSize] = useState<{width: number; height: number}>();
  return (
    <View
      className="grow"
      onLayout={({nativeEvent}) => {
        const {width, height} = nativeEvent.layout;
        setSize({width, height});
      }}
    >
      <View accessibilityElementsHidden importantForAccessibility="no-hide-descendants">
        {look}
      </View>
      <MenuView
        style={StyleSheet.absoluteFill}
        colorScheme="dark"
        actions={kindles.map(({id, name}) => ({id, title: name}))}
        onPressAction={({nativeEvent}) => {
          kindles.find(({id}) => id === nativeEvent.event)?.send();
        }}
      >
        <View accessible accessibilityRole="button" accessibilityLabel={label} style={size} />
      </MenuView>
    </View>
  );
}

function SendingSymbol({status, color}: {status: KindleAction['status']; color: string}) {
  switch (status) {
    case 'ready':
      return <ActionSymbol name={{ios: 'paperplane', android: 'send'}} color={color} />;
    case 'sending':
      return <ActivityIndicator size={SYMBOL_SIZE} color={color} />;
    case 'sent':
      return <ActionSymbol name={{ios: 'checkmark', android: 'check'}} color={color} />;
  }
}

/** An action of a file as a button draws it: its symbol and its label, on pink for the main one. */
function ActionLook({
  isMain,
  renderSymbol,
  label,
}: {
  isMain: boolean;
  /** Returns its symbol, in the color of its label */
  renderSymbol: (color: string) => ReactNode;
  label: string;
}) {
  const color = String(
    useCSSVariable(isMain ? '--color-primary-foreground' : '--color-foreground'),
  );
  return (
    <View
      className={`min-h-11 flex-row items-center justify-center gap-related rounded-control border px-2 ${
        isMain ? 'border-transparent bg-primary' : 'border-border bg-secondary'
      }`}
    >
      {/* An iPhone's screen reader would start the button with the symbol's name */}
      <View accessibilityElementsHidden importantForAccessibility="no-hide-descendants">
        {renderSymbol(color)}
      </View>
      <Text
        className={`shrink text-sm font-semibold ${isMain ? 'text-primary-foreground' : 'text-foreground'}`}
      >
        {label}
      </Text>
    </View>
  );
}

function ActionSymbol({
  name,
  color,
}: {
  name: {ios: SFSymbol; android: AndroidSymbol};
  color: string;
}) {
  return <SymbolView name={name} tintColor={color} size={SYMBOL_SIZE} />;
}

/** The note once a Book is sent. Amazon never tells, so it says what to check when nothing comes. */
function SentNote({senderAddress}: {senderAddress: string}) {
  const {t} = useTranslation('core');
  return (
    <View accessibilityLiveRegion="polite" className="gap-3 pt-2">
      <Text className="text-base text-muted-foreground">
        <Trans
          t={t}
          i18nKey={$ => $.core.kindles.sentNote}
          components={{
            store: (
              <Text
                accessibilityRole="link"
                className="text-foreground underline"
                onPress={() => {
                  void Linking.openURL(deviceAmazonStore().kindleSettingsUrl);
                }}
              />
            ),
          }}
        />
      </Text>
      <SenderAddress address={senderAddress} />
    </View>
  );
}
