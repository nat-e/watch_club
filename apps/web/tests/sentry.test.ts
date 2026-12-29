import type {BrowserOptions, ErrorEvent} from '@sentry/react';
import {QueryClient} from '@tanstack/react-query';
import {getInstanceOptions} from '@watchclub/api';
import {beforeEach, describe, expect, it, vi} from 'vitest';
import {startSentry} from '@/sentry';

const {init} = vi.hoisted(() => ({init: vi.fn<(options: BrowserOptions) => void>()}));

vi.mock('@sentry/react', () => ({init, captureReactException: vi.fn()}));

/** The page that the QR code of an App Sign-In Link opens */
const PAGE = 'https://watchclub.example.com/get-app';

/** Returns the report of an error as Sentry sends it. */
async function reportOf(event: ErrorEvent) {
  const [options] = init.mock.lastCall ?? [];
  return await options?.beforeSend?.(event, {originalException: new TypeError('bug')});
}

beforeEach(async () => {
  const queryClient = new QueryClient();
  queryClient.setQueryData(getInstanceOptions().queryKey, {
    name: 'Kflix',
    version: '0.1.0',
    // biome-ignore-start lint/style/useNamingConvention: the API uses snake_case field names
    needs_setup: false,
    web_sentry_dsn: 'https://key@sentry.example.com/1',
    mobile_sentry_dsn: null,
    sentry_environment: 'production',
    // biome-ignore-end lint/style/useNamingConvention: the API uses snake_case field names
  });
  queryClient.setDefaultOptions({queries: {staleTime: Number.POSITIVE_INFINITY}});
  await startSentry(queryClient);
});

describe('startSentry', () => {
  it('keeps the token of an App Sign-In Link out of the reports', async () => {
    const report = await reportOf({
      type: undefined,
      request: {url: `${PAGE}#token=secret`},
      breadcrumbs: [
        {category: 'navigation', data: {from: '/', to: '/get-app#token=secret'}},
        {category: 'ui.click', message: 'body > button'},
      ],
      exception: {
        values: [{type: 'TypeError', stacktrace: {frames: [{filename: `${PAGE}#token=secret`}]}}],
      },
    });

    expect(JSON.stringify(report)).not.toContain('secret');
    expect(report?.request?.url).toBe(PAGE);
    expect(report?.breadcrumbs?.[0]?.data).toMatchObject({from: '/', to: '/get-app'});
  });
});
