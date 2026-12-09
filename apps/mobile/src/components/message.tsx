import {Column} from '@expo/ui';
import type {ReactNode} from 'react';
import {Text, View} from 'react-native';
import {Host} from '@/components/host';
import {Description} from '@/components/text';

/**
 * A message in the middle of a list that has nothing to show, such as an error: its title, if any,
 * its text, and the buttons that act on it, if any.
 */
export function Message({
  title,
  text,
  children,
}: {
  title?: string;
  text: string;
  children?: ReactNode;
}) {
  return (
    <View className="grow justify-center gap-4 p-6">
      {/* React Native's text, as @expo/ui's can't be a heading for Android's screen readers */}
      {title !== undefined && (
        <Text
          accessibilityRole="header"
          className="text-center text-xl font-semibold text-foreground"
        >
          {title}
        </Text>
      )}
      <Host matchContents={{vertical: true}}>
        <Column alignment="center" spacing={16} style={{width: '100%'}}>
          <Description centered>{text}</Description>
          {children}
        </Column>
      </Host>
    </View>
  );
}
