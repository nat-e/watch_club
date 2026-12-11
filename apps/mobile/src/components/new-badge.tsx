import {Text} from 'react-native';

/**
 * The badge of something the User hasn't seen yet, such as a Content Request completed since they
 * last opened My Requests: its text, such as "New", in the highlight color.
 */
export function NewBadge({children, className}: {children: string; className?: string}) {
  return (
    <Text
      className={`overflow-hidden rounded-full border border-highlight-border bg-highlight-subtle px-related py-0.5 text-xs font-semibold text-highlight ${className ?? ''}`}
    >
      {children}
    </Text>
  );
}
