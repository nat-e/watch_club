import {Column, ScrollView} from '@expo/ui';
import {frame} from '@expo/ui/swift-ui/modifiers';
import type {ReactNode} from 'react';
import {Host} from '@/components/host';
import {Description} from '@/components/text';

/**
 * A screen with a form: an optional description, then its fields and buttons in a column that
 * scrolls, which the platform draws.
 */
export function FormScreen({description, children}: {description?: string; children: ReactNode}) {
  return (
    <Host style={{flex: 1}}>
      <ScrollView>
        <Column
          spacing={16}
          style={{padding: 24, width: '100%'}}
          // On iOS, as wide as a phone at most, in the middle of an iPad
          modifiers={[frame({maxWidth: 576}), frame({maxWidth: Number.POSITIVE_INFINITY})]}
        >
          {description !== undefined && <Description>{description}</Description>}
          {children}
        </Column>
      </ScrollView>
    </Host>
  );
}
