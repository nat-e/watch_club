/**
 * The options of e2e's mobile engine that run the tests on the worktree's own iOS Simulator and
 * Android Emulator: e2e leases a mobile target's device when a run or a live session starts, and
 * releases it when it ends.
 */
import type {MobileOptions, MobilePlatform} from '@e2e-dev/mobile';
import {createAgentDeviceClient, isAgentDeviceError} from 'agent-device';
import {runScript, WORKTREE} from './worktree.ts';

/**
 * Returns the options of the mobile engine that make it run on a device of the worktree's own for the
 * platform: a new one, with the development build, deleted at the end. See `scripts/e2e/devices.sh`.
 */
export function worktreeMobileOptions(platform: MobilePlatform): MobileOptions {
  // The worktrees share agent-device's process, and its sessions with it: each needs its own
  const session = `${WORKTREE.device}-${platform}`;

  return {
    platform,
    session,
    device: {
      name: WORKTREE.device,
      async acquire(request) {
        // A killed run's session would keep the next one off the new device
        await closeSession(session);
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
        // No daemon nor lease scope: the engine's own agent-device drives the local device, by name
        return {id: WORKTREE.device, device: WORKTREE.device, client: {}};
      },
      async release(_lease, context) {
        await closeSession(session);
        await runScript(
          'scripts/e2e/devices.sh',
          ['delete', WORKTREE.device, platform],
          context.signal,
        );
      },
    },
  };
}

/** Closes agent-device's session on the platform's device, if a run left it open. */
async function closeSession(session: string): Promise<void> {
  try {
    // The engine adds the number of its worker, and the tests only have one
    await createAgentDeviceClient({session: `${session}-0`}).sessions.close();
  } catch (error) {
    if (!(isAgentDeviceError(error) && error.code === 'SESSION_NOT_FOUND')) {
      throw error;
    }
  }
}
