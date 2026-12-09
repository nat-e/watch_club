/**
 * The worktree's iOS Simulator and Android Emulator, as e2e's device provider: e2e leases a mobile
 * target's device when a run or a live session starts, and releases it when it ends.
 */
import type {DeviceProvider} from '@e2e-dev/mobile';
import {developmentBuild} from './development-builds.ts';
import {runScript, WORKTREE} from './worktree.ts';

/**
 * Returns the provider of the worktree's device for the platform: it creates the device unless it
 * exists, boots it without a window, installs the development build, and shuts it down at the end.
 * See `scripts/e2e/devices.sh`.
 */
export function worktreeDevice(platform: 'ios' | 'android'): DeviceProvider {
  return {
    name: WORKTREE.device,
    async acquire(request) {
      try {
        await runScript(
          'scripts/e2e/devices.sh',
          ['start', WORKTREE.device, platform, developmentBuild(platform)],
          request.signal,
        );
      } catch (error) {
        // e2e only releases the leases it got, and the device may have booted
        await runScript('scripts/e2e/devices.sh', ['stop', WORKTREE.device, platform]);
        throw error;
      }
      // No daemon nor lease scope: the engine's own agent-device drives the local device, by name,
      // which stays when the worktree's device is deleted and created again
      return {id: WORKTREE.device, device: WORKTREE.device, client: {}};
    },
    async release(_lease, context) {
      await runScript(
        'scripts/e2e/devices.sh',
        ['stop', WORKTREE.device, platform],
        context.signal,
      );
    },
  };
}
