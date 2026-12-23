import {Link, linkOptions} from '@tanstack/react-router';
import {type ForYouCard, type ForYouTarget, useForYou} from '@watchclub/core/home/for-you';
import {CircleCheckIcon, ListIcon, type LucideIcon, MessageCircleIcon} from 'lucide-react';
import {useId} from 'react';
import {useTranslation} from 'react-i18next';
import {contentLink} from '@/components/contents/content-page';
import {Poster} from '@/components/contents/poster';
import {ScrollRow} from '@/components/scroll-row';
import {SomethingWentWrong} from '@/components/something-went-wrong';
import {Button} from '@/components/ui/button';

/** The icon of what each card opens, beside the reason it's for the User */
const TARGET_ICONS: Record<ForYouTarget['kind'], LucideIcon> = {
  conversation: MessageCircleIcon,
  content: CircleCheckIcon,
  playlist: ListIcon,
};

/**
 * For You on Home, as in the Phoenix app: a card for each thing addressed to the User lately, in a
 * row that scrolls sideways, or what it's for while there's none. Nothing while it loads.
 */
export function ForYouSection() {
  const {t} = useTranslation('core');
  const headingId = useId();
  const {status, cards, retry} = useForYou();
  if (status === 'loading') {
    return null;
  }

  return (
    <section aria-labelledby={headingId} className="flex min-w-0 flex-col gap-4">
      <h2 id={headingId} className="font-heading text-xl font-semibold">
        {t($ => $.core.home.forYou)}
      </h2>
      {status === 'failed' && (
        <div className="flex flex-col items-start gap-2">
          <SomethingWentWrong />
          <Button variant="secondary" onClick={retry}>
            {t($ => $.core.controls.tryAgain)}
          </Button>
        </div>
      )}
      {status === 'done' && cards.length === 0 && (
        <p className="text-muted-foreground">{t($ => $.core.home.forYouEmpty)}</p>
      )}
      {cards.length > 0 && (
        <ScrollRow list>
          {cards.map(card => (
            <li key={card.id} className="flex w-72">
              <ForYouCardView card={card} />
            </li>
          ))}
        </ScrollRow>
      )}
    </section>
  );
}

/** A card of For You: a poster, then the reason it's for the User, its title and its details. */
function ForYouCardView({card}: {card: ForYouCard}) {
  const Icon = TARGET_ICONS[card.target.kind];
  return (
    <Link
      {...targetLink(card.target)}
      className="flex w-full gap-group rounded-card border border-border-subtle bg-card p-related shadow-card transition-colors hover:bg-accent"
    >
      <Poster
        image={card.poster}
        width={80}
        placeholderIcon={card.target.kind === 'playlist' ? ListIcon : undefined}
        className="w-20 self-start"
      />
      <span className="flex min-w-0 flex-1 flex-col gap-related py-tight">
        <span className="flex items-center gap-tight text-sm font-semibold text-highlight">
          <Icon className="size-icon-sm shrink-0" />
          <span className="truncate">{card.reason}</span>
        </span>
        <span className="truncate font-semibold">{card.title}</span>
        {card.details !== null && (
          <span className="line-clamp-2 text-sm text-muted-foreground">{card.details}</span>
        )}
      </span>
    </Link>
  );
}

/** Returns the link to what a card opens. */
function targetLink(target: ForYouTarget) {
  switch (target.kind) {
    case 'conversation':
      return linkOptions({to: '/inbox/$id', params: {id: target.conversationId}});
    case 'content':
      return contentLink(target.content);
    case 'playlist':
      return linkOptions({to: '/playlists/$id', params: {id: target.playlistId}});
  }
}
