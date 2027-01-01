import {defineConfig} from 'vitest/config';

export default defineConfig({
  // The tests import the app's code through `@/`, as the app does
  resolve: {tsconfigPaths: true},
  // Node's own test runner runs the scripts' tests
  test: {include: ['tests/**/*.test.ts']},
});
