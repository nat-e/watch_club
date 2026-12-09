/**
 * The worktree's end-to-end test stack, as an e2e service: e2e starts it before a run, or before the
 * first live session of `e2e mcp`.
 */
import {defineService} from 'e2e';
import {runScript, worktree} from './worktree.ts';

/**
 * The test stack, from the same data each time: see `scripts/e2e/start.sh`. Once the run or the last
 * session ends, it shuts the worktree's Simulator and Emulator down, and leaves the stack's processes
 * running for the next run.
 */
export const testStack = defineService({
  // The first run, and the first after the seed or the migrations change, fill the template database
  startupTimeout: 15 * 60_000,
  shutdownTimeout: 60_000,
  async *start({signal}) {
    await runScript('scripts/e2e/start.sh', [], signal);
    yield {};
    await runScript('scripts/e2e/devices.sh', ['shutdown', worktree.device]);
  },
});
