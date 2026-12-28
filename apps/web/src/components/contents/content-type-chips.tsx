import {Radio} from '@base-ui/react/radio';
import {RadioGroup} from '@base-ui/react/radio-group';
import type {ContentType} from '@watchclub/api';
import {CONTENT_TYPES, useContentTypeChipNames} from '@watchclub/core/contents/content';
import {cn} from 'cn';
import {useTranslation} from 'react-i18next';
import {CONTENT_TYPE_ICONS} from '@/components/contents/content-type-icons';
import {toggleVariants} from '@/components/ui/toggle';

/**
 * The chips that pick one Content Type, such as the one Browse shows. They have no box of their own:
 * each is an item of the row around them, which wraps or scrolls.
 */
export function ContentTypeChips({
  contentType,
  onContentTypeChange,
}: {
  contentType: ContentType;
  onContentTypeChange: (contentType: ContentType) => void;
}) {
  const {t} = useTranslation('core');
  const names = useContentTypeChipNames();
  return (
    <RadioGroup
      aria-label={t($ => $.core.contentTypes.label)}
      value={contentType}
      onValueChange={onContentTypeChange}
      className="contents"
    >
      {CONTENT_TYPES.map(option => {
        const Icon = CONTENT_TYPE_ICONS[option];
        return (
          // `cn` lets the chip's classes replace the toggle's defaults, as `Toggle` does
          <Radio.Root
            key={option}
            value={option}
            // In a `ScrollRow`, which only styles its own children, they keep their width and snap
            className={cn(toggleVariants({variant: 'chip', size: 'sm'}), 'shrink-0 snap-start')}
          >
            <Icon />
            {names[option]}
          </Radio.Root>
        );
      })}
    </RadioGroup>
  );
}
