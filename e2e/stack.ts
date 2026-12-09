/**
 * The worktree's end-to-end test stack, as an e2e service: e2e starts it before a run, or before the
 * first live session of `e2e mcp`.
 */
import {defineService} from 'e2e';
import {runScript} from './worktree.ts';

/**
 * The test stack, from the same data each time: see `scripts/e2e/start.sh`. Its processes keep
 * running after the run, for the next one.
 */
export const TEST_STACK = defineService({
  // The first run, and the first after the seed or the migrations change, fill the template database
  startupTimeout: 15 * 60_000,
  async *start({signal}) {
    await runScript('scripts/e2e/start.sh', [], signal);
    yield {};
  },
});
