import type {ContentType} from '@watchclub/api';
import {CONTENT_TYPES, useContentTypeChipNames} from '@watchclub/core/contents/content';
import {useTranslation} from 'react-i18next';
import {ChoiceChips} from '@/components/choice-chips';

/**
 * The chips that pick one Content Type, such as the one Browse shows, in a row that scrolls sideways
 * when they don't fit.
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
    <ChoiceChips
      label={t($ => $.core.contents.contentType)}
      options={CONTENT_TYPES.map(option => ({value: option, label: names[option]}))}
      value={contentType}
      onChange={onContentTypeChange}
    />
  );
}
