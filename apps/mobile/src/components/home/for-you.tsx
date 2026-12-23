import {Button} from '@expo/ui';
import {type ForYouCard, type ForYouTarget, useForYou} from '@watchclub/core/home/for-you';
import {SymbolView, type SymbolViewProps} from 'expo-symbols';
import {useTranslation} from 'react-i18next';
import {Pressable, Text, View} from 'react-native';
import {useCSSVariable} from 'uniwind';
import {openContentScreen} from '@/components/contents/content-screen';
import {Poster} from '@/components/contents/poster';
import {openConversationScreen} from '@/components/conversations/conversation-row';
import {Message} from '@/components/message';
import {openPlaylistScreen} from '@/components/playlists/playlist-row';
import {ScrollRow} from '@/components/scroll-row';

/** The symbol of what each card opens, beside the reason it's for the User */
const TARGET_SYMBOLS: Record<ForYouTarget['kind'], SymbolViewProps['name']> = {
  conversation: {ios: 'bubble.left', android: 'chat_bubble'},
  content: {ios: 'checkmark.circle', android: 'check_circle'},
  playlist: {ios: 'list.bullet', android: 'list'},
};

/**
 * For You on Home, as on the web app: a card for each thing addressed to the User lately, in a row
 * that scrolls sideways, or what it's for while there's none. Nothing while it loads.
 */
export function ForYouSection() {
  const {t} = useTranslation('core');
  const {status, cards, retry} = useForYou();
  if (status === 'loading') {
    return null;
  }

  return (
    <View className="gap-3">
      <Text accessibilityRole="header" className="px-4 font-heading text-xl text-foreground">
        {t($ => $.core.home.forYou)}
      </Text>
      {status === 'failed' && (
        <Message text={t($ => $.core.errors.somethingWentWrong)}>
          <Button variant="outlined" label={t($ => $.core.controls.tryAgain)} onPress={retry} />
        </Message>
      )}
      {status === 'done' && cards.length === 0 && (
        <Text className="px-4 text-base text-muted-foreground">
          {t($ => $.core.home.forYouEmpty)}
        </Text>
      )}
      {cards.length > 0 && (
        <ScrollRow contentContainerClassName="gap-4 px-4">
          {cards.map(card => (
            <ForYouCardView key={card.id} card={card} />
          ))}
        </ScrollRow>
      )}
    </View>
  );
}

/** A card of For You: a poster, then the reason it's for the User, its title and its details. */
function ForYouCardView({card}: {card: ForYouCard}) {
  const highlight = String(useCSSVariable('--color-highlight'));
  const {target} = card;
  // Without the symbol, whose name screen readers would read
  const spokenTexts = [card.reason, card.title, card.details].filter(text => text !== null);
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={spokenTexts.join(', ')}
      onPress={() => {
        openTarget(target);
      }}
      className="w-72 flex-row gap-4 rounded-xl border border-border-subtle bg-card p-2 shadow-sm active:bg-pressed focus:border-ring"
    >
      <Poster
        image={card.poster}
        width={72}
        placeholderSymbol={target.kind === 'playlist' ? TARGET_SYMBOLS.playlist : undefined}
      />
      <View className="flex-1 gap-1.5 py-1">
        <View className="flex-row items-center gap-1">
          <SymbolView name={TARGET_SYMBOLS[target.kind]} tintColor={highlight} size={16} />
          <Text numberOfLines={1} className="shrink text-sm font-semibold text-highlight">
            {card.reason}
          </Text>
        </View>
        <Text numberOfLines={1} className="text-base font-semibold text-foreground">
          {card.title}
        </Text>
        {card.details !== null && (
          <Text numberOfLines={2} className="text-sm text-muted-foreground">
            {card.details}
          </Text>
        )}
      </View>
    </Pressable>
  );
}

/** Opens the screen of what a card opens, in its tab. */
function openTarget(target: ForYouTarget): void {
  switch (target.kind) {
    case 'conversation':
      openConversationScreen(target.conversationId);
      break;
    case 'content':
      openContentScreen(target.content);
      break;
    case 'playlist':
      openPlaylistScreen(target.playlistId);
      break;
  }
}
