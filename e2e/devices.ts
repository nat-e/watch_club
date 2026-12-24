/**
 * The worktree's iOS Simulator and Android Emulator, as e2e's device provider: e2e leases a mobile
 * target's device when a run or a live session starts, and releases it when it ends.
 */
import path from 'node:path';
import type {DeviceProvider} from '@e2e-dev/mobile';
import {runScript, WORKTREE} from './worktree.ts';

/**
 * Returns the provider of the worktree's device for the platform: a new one, with the development
 * build, deleted at the end. See `scripts/e2e/devices.sh`.
 */
export function worktreeDevice(platform: 'ios' | 'android'): DeviceProvider {
  return {
    name: WORKTREE.device,
    async acquire(request) {
      try {
        await runScript(
          'scripts/e2e/devices.sh',
          ['start', WORKTREE.device, platform],
          request.signal,
        );
      } catch (error) {
        // e2e only releases the leases it got, and the device may have booted
        await runScript('scripts/e2e/devices.sh', ['delete', WORKTREE.device, platform]);
        throw error;
      }
      // agent-device starts a process for each state folder, instead of one that all the worktrees
      // share. The script stops it with the device
      const stateDir = path.resolve(import.meta.dirname, '../tmp/agent-device', platform);
      return {id: WORKTREE.device, device: WORKTREE.device, client: {stateDir}};
    },
    async release(_lease, context) {
      await runScript(
        'scripts/e2e/devices.sh',
        ['delete', WORKTREE.device, platform],
        context.signal,
      );
    },
  };
}
