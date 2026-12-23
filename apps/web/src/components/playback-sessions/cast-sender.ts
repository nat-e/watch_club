/**
 * Casting from Chrome, on a computer or an Android phone, with Google's Web Sender. In development,
 * the emulator stands for Google Cast, and opens the TV in a window: see `vite-plugins/tv.ts`.
 */
import type {CastSender, TvLink} from '@watchclub/core/playback-sessions/casting';

/**
 * The Cast app, whose receiver page Google Cast opens on the TV: the edge one, which
 * `.github/workflows/cast-receiver.yml` publishes
 */
const CAST_APP_ID = '8DEDC147';

/** The channel that the receiver page of every Instance listens on: it can't change */
const NAMESPACE = 'urn:x-cast:club.watch';

const SENDER_SCRIPT = 'https://www.gstatic.com/cv/js/sender/v1/cast_sender.js?loadCastFramework=1';

/** Google's context, once its script loaded, or null where this browser can't cast. */
let castContext: Promise<cast.framework.CastContext | null> | null = null;

/** The way the web app reaches TVs. Google's script loads the first time it's asked for. */
export const CHROME_CAST_SENDER: CastSender = {
  // Whether there's a TV or not: Chrome only looks for them on a computer once its list opens
  isAvailable: async () => (await getCastContext()) !== null,

  connect: async () => {
    const context = await getCastContext();
    if (context === null) {
      return null;
    }

    try {
      if (context.getCurrentSession() === null) {
        await context.requestSession();
      }
    } catch (error) {
      // Google's API throws its own codes, rather than Errors
      if (error === chrome.cast.ErrorCode.CANCEL) {
        return null;
      }
      throw error;
    }
    const session = context.getCurrentSession();
    return session && tvLink(session);
  },
};

function tvLink(session: cast.framework.CastSession): TvLink {
  return {
    tvName: session.getCastDevice().friendlyName,
    sendToken: async token => {
      await session.sendMessage(NAMESPACE, {origin: window.location.origin, token});
    },
    end: () => {
      session.endSession(/* stopCasting= */ true);
    },
  };
}

function getCastContext(): Promise<cast.framework.CastContext | null> {
  castContext ??= loadCastContext().catch(() => null);
  return castContext;
}

/** Loads Google's script, unless this browser can't cast: outside Chrome, or without HTTPS. */
async function loadCastContext(): Promise<cast.framework.CastContext | null> {
  const isChrome = 'chrome' in window;
  // The TV loads WatchClub from this address, and only accepts HTTPS
  if (!isChrome || !(import.meta.env.DEV || window.location.protocol === 'https:')) {
    return null;
  }

  if (import.meta.env.DEV) {
    await loadScript('/dev/cast/presentation-polyfill.js');
    await loadScript('/dev/cast/cast-sender-emulator.js', {receiverUrl: '/dev/cast/receiver'});
  }
  const isAvailable = new Promise<boolean>(resolve => {
    window.__onGCastApiAvailable = resolve;
  });
  await loadScript(SENDER_SCRIPT);
  if (!(await isAvailable)) {
    return null;
  }

  const context = cast.framework.CastContext.getInstance();
  context.setOptions({
    receiverApplicationId: CAST_APP_ID,
    // Finds the TV again that a tab of this browser cast to
    autoJoinPolicy: chrome.cast.AutoJoinPolicy.ORIGIN_SCOPED,
  });
  return context;
}

/** Runs a script, which reads its settings from its `data-` attributes. */
function loadScript(src: string, settings: DOMStringMap = {}): Promise<void> {
  return new Promise((resolve, reject) => {
    const script = document.createElement('script');
    script.src = src;
    Object.assign(script.dataset, settings);
    script.onload = () => {
      resolve();
    };
    script.onerror = () => {
      reject(new Error(`${src} didn't load`));
    };
    document.head.append(script);
  });
}
