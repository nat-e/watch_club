import {MutationObserver, onlineManager, QueryObserver} from '@tanstack/react-query';
import {type ContinueWatchingItem, client} from '@watchclub/api';
import {afterEach, describe, expect, it, vi} from 'vitest';
import {createQueryClient} from '../../src/query-client';
import {hideMutation} from '../../src/watch-progress/continue-watching';
import {continueWatchingQuery} from '../../src/watch-progress/watch-progress';

client.setConfig({baseUrl: 'https://watchclub.example.com'});

afterEach(() => {
  vi.unstubAllGlobals();
  onlineManager.setOnline(true);
});

describe('hideMutation', () => {
  it('is saving until Continue Watching has reloaded, so the Content never shows again in between', async () => {
    vi.stubGlobal('fetch', () => Promise.resolve(new Response(null, {status: 204})));
    const queryClient = createQueryClient();
    queryClient.setQueryData(continueWatchingQuery.queryKey, []);
    const reload = Promise.withResolvers<ContinueWatchingItem[]>();
    const reloadContinueWatching = vi.fn(() => reload.promise);
    // Home shows it
    const leaveHome = new QueryObserver(queryClient, {
      queryKey: continueWatchingQuery.queryKey,
      queryFn: reloadContinueWatching,
      staleTime: Number.POSITIVE_INFINITY,
    }).subscribe(() => undefined);

    const hiding = new MutationObserver(queryClient, hideMutation).mutate('example-movie');
    await vi.waitFor(() => {
      expect(reloadContinueWatching).toHaveBeenCalledOnce();
    });
    const savingWhileItReloads = queryClient.isMutating();
    reload.resolve([]);
    await hiding;
    leaveHome();

    expect(savingWhileItReloads).toBe(1);
    expect(queryClient.isMutating()).toBe(0);
  });

  it('fails at once when the device is offline', async () => {
    vi.stubGlobal('fetch', () => Promise.reject(new TypeError('Failed to fetch')));
    onlineManager.setOnline(false);
    const queryClient = createQueryClient();

    const hiding = new MutationObserver(queryClient, hideMutation).mutate('example-movie');
    hiding.then(
      () => console.log('done'),
      e => console.log('ERR', e),
    );

    await expect(hiding).rejects.toThrow();
    expect(queryClient.isMutating()).toBe(0);
  });
});
