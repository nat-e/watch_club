/** The hls.js engine behind the web Player's video, which comes and goes as the video loads. */
import type {HlsJsAdapter} from '@videojs/react/media/hlsjs-video';
import type Hls from 'hls.js';

/**
 * Calls `attach` with the engine of the video, now or once it loads, then with each one that replaces
 * it. Calls the function that `attach` returned once its engine is no longer the video's. Returns the
 * function that ends it all.
 */
export function followEngine(
  adapter: HlsJsAdapter,
  attach: (engine: Hls) => () => void,
): () => void {
  let attachedEngine: Hls | null = null;
  let detach: (() => void) | null = null;

  const attachCurrentEngine = () => {
    const {engine} = adapter;
    if (engine === attachedEngine) {
      return;
    }
    detach?.();
    attachedEngine = engine;
    detach = engine === null ? null : attach(engine);
  };

  attachCurrentEngine();
  adapter.addEventListener('loadstart', attachCurrentEngine);

  return () => {
    adapter.removeEventListener('loadstart', attachCurrentEngine);
    detach?.();
  };
}
