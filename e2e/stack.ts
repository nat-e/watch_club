/**
 * The worktree's end-to-end test stack, as an e2e service: e2e starts it before a run, or before the
 * first live session of `e2e mcp`.
 */
import {defineService} from 'e2e';
import {runScript, runScriptSync, WORKTREE} from './worktree.ts';

/**
 * The test stack, from the same data each time: see `scripts/e2e/start.sh`. Once the run or the last
 * session ends, or its start fails, it shuts the worktree's Simulator and Emulator down, and leaves
 * the stack's processes running for the next run.
 */
export const TEST_STACK = defineService({
  // The first run, and the first after the seed or the migrations change, fill the template database
  startupTimeout: 15 * 60_000,
  shutdownTimeout: 60_000,
  async *start({signal}) {
    try {
      await runScript('scripts/e2e/start.sh', [], signal);
      yield {};
    } finally {
      await runScript('scripts/e2e/devices.sh', ['shutdown', WORKTREE.device]);
    }
  },
});

/**
 * Creates the worktree's Simulator and Emulator unless they exist, without booting them. e2e boots a
 * mobile target's device before it starts the services, so they must exist before.
 */
export function createDevices(): void {
  runScriptSync('scripts/e2e/devices.sh', ['create', WORKTREE.device]);
}
