import {Stack} from 'expo-router';

/** The screens of signed-in Users: the tabs, and those that open over them. */
export default function SignedInLayout() {
  return (
    <Stack>
      <Stack.Screen name="(tabs)" options={{headerShown: false}} />
    </Stack>
  );
}
