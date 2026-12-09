/**
 * The colors of Users' avatars, as in the Phoenix app: each User keeps one, which tells them apart.
 * Tailwind's raw palette colors, rather than the theme's tokens. `theme.css` lists this file in
 * Tailwind's sources, so both apps build these classes.
 */

const AVATAR_COLORS = [
  'bg-blue-500',
  'bg-emerald-500',
  'bg-amber-500',
  'bg-red-500',
  'bg-violet-500',
  'bg-cyan-500',
  'bg-lime-500',
  'bg-orange-500',
  'bg-pink-500',
  'bg-indigo-500',
  'bg-teal-500',
  'bg-purple-500',
  'bg-green-500',
  'bg-rose-500',
  'bg-sky-500',
  'bg-lime-600',
  'bg-red-600',
  'bg-violet-600',
  'bg-emerald-600',
  'bg-amber-600',
];

/** Returns the class of the color of the avatar of the User with this ID, the same each time. */
export function avatarColor(userId: string): string {
  let hash = 0;
  for (const character of userId) {
    hash = (hash * 31 + (character.codePointAt(0) ?? 0)) % 2_147_483_647;
  }
  return AVATAR_COLORS[hash % AVATAR_COLORS.length] ?? 'bg-blue-500';
}
