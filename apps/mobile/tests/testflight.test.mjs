import {generateKeyPairSync, verify} from 'node:crypto';
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest';
import {giveBuildToTesters} from '../scripts/testflight.mjs';

const {privateKey, publicKey} = generateKeyPairSync('ec', {namedCurve: 'P-256'});

const BUILD = {bundleId: 'com.example.app', version: '1.2.0', number: '202701011200'};
const WHAT_TO_TEST = 'See what is new: https://example.com/v1.2.0';

const INTERNAL_GROUP = {id: 'internal', isInternalGroup: true, hasAccessToAllBuilds: false};
const EXTERNAL_GROUP = {id: 'external', isInternalGroup: false};
const ALL_BUILDS_GROUP = {id: 'all-builds', isInternalGroup: true, hasAccessToAllBuilds: true};

const SUBMISSION = 'POST /v1/betaAppReviewSubmissions';
const GROUPS = 'POST /v1/builds/build-1/relationships/betaGroups';
const BETA_DETAIL = 'PATCH /v1/buildBetaDetails/detail-1';

/** Stands in for Apple's API with one app and its build, which a test sets up as it needs. */
class FakeAppStoreConnect {
  /** The states that Apple lists the build with, one per request. The last one stays. */
  processingStates = ['VALID'];
  externalState = 'READY_FOR_BETA_SUBMISSION';
  isAutoNotifyEnabled = false;
  localizations = [{id: 'en', locale: 'en-US'}];
  groups = [INTERNAL_GROUP, EXTERNAL_GROUP];
  groupIdsWithBuild = [];

  /** Answers given instead of the usual ones, by request: each is used once. */
  failures = new Map();

  /** The changes that were asked for: `[request, data]`. */
  changes = [];
  tokens = [];

  answer(url, {method, headers, body}) {
    const {origin, pathname, searchParams} = new URL(url);
    expect(origin).toBe('https://api.appstoreconnect.apple.com');
    this.tokens.push(headers.authorization.replace('Bearer ', ''));

    const request = `${method} ${pathname}`;
    const failure = this.failures.get(request);
    if (failure !== undefined) {
      this.failures.delete(request);
      return Promise.resolve(failure);
    }

    if (method !== 'GET') {
      this.changes.push([request, JSON.parse(body).data]);
      return Promise.resolve(new Response(null, {status: 204}));
    }
    return Promise.resolve(Response.json({data: this.read(pathname, searchParams)}));
  }

  read(pathname, query) {
    switch (pathname) {
      case '/v1/apps':
        return [
          resource('apps', {id: 'app-1', bundleId: BUILD.bundleId, primaryLocale: 'en-US'}),
        ].filter(app => app.attributes.bundleId === query.get('filter[bundleId]'));
      case '/v1/builds': {
        expect(query.get('filter[app]')).toBe('app-1');
        expect(query.get('filter[version]')).toBe(BUILD.number);
        expect(query.get('filter[preReleaseVersion.version]')).toBe(BUILD.version);
        const [processingState] = this.processingStates;
        if (this.processingStates.length > 1) {
          this.processingStates.shift();
        }
        return processingState === 'UNLISTED'
          ? []
          : [resource('builds', {id: 'build-1', processingState})];
      }
      case '/v1/builds/build-1/buildBetaDetail':
        return resource('buildBetaDetails', {
          id: 'detail-1',
          autoNotifyEnabled: this.isAutoNotifyEnabled,
          externalBuildState: this.externalState,
        });
      case '/v1/builds/build-1/betaBuildLocalizations':
        return this.localizations.map(localization =>
          resource('betaBuildLocalizations', localization),
        );
      case '/v1/betaGroups':
        return this.groups
          .filter(({id}) => !query.has('filter[builds]') || this.groupIdsWithBuild.includes(id))
          .map(group => resource('betaGroups', group));
      default:
        throw new Error(`Apple's API has no ${pathname}`);
    }
  }

  /** Returns the data sent with a change, or undefined when it wasn't asked for. */
  dataOf(request) {
    return this.changes.find(([changeRequest]) => changeRequest === request)?.[1];
  }
}

function resource(type, {id, ...attributes}) {
  return {type, id, attributes};
}

/** Gives the build to the testers, without really waiting. */
async function run() {
  const result = giveBuildToTesters({
    build: BUILD,
    whatToTest: WHAT_TO_TEST,
    apiKey: {
      id: 'key-1',
      issuerId: 'issuer-1',
      privateKey: privateKey.export({type: 'pkcs8', format: 'pem'}),
    },
  }).then(
    () => undefined,
    error => error,
  );
  await vi.runAllTimersAsync();
  const error = await result;
  if (error) {
    throw error;
  }
}

let apple;

beforeEach(() => {
  apple = new FakeAppStoreConnect();
  vi.useFakeTimers();
  vi.stubGlobal('fetch', (url, options) => apple.answer(url, options));
  vi.spyOn(console, 'log').mockImplementation(() => undefined);
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe('giveBuildToTesters', () => {
  it('waits for Apple to process the build, then submits it and adds it to the groups', async () => {
    apple.processingStates = ['UNLISTED', 'PROCESSING', 'VALID'];

    await run();

    expect(apple.changes).toEqual([
      [
        BETA_DETAIL,
        {type: 'buildBetaDetails', id: 'detail-1', attributes: {autoNotifyEnabled: true}},
      ],
      [
        'PATCH /v1/betaBuildLocalizations/en',
        {type: 'betaBuildLocalizations', id: 'en', attributes: {whatsNew: WHAT_TO_TEST}},
      ],
      [
        SUBMISSION,
        {
          type: 'betaAppReviewSubmissions',
          relationships: {build: {data: {type: 'builds', id: 'build-1'}}},
        },
      ],
      [
        GROUPS,
        [
          {type: 'betaGroups', id: 'internal'},
          {type: 'betaGroups', id: 'external'},
        ],
      ],
    ]);
  });

  it('signs each request with a token that Apple accepts, even after a long wait', async () => {
    const startedAt = Date.now() / 1000;
    apple.processingStates = [...Array.from({length: 100}, () => 'PROCESSING'), 'VALID'];

    await run();

    const [header, payload, signature] = apple.tokens.at(-1).split('.');
    const decode = part => JSON.parse(Buffer.from(part, 'base64url').toString());
    expect(decode(header)).toEqual({alg: 'ES256', kid: 'key-1', typ: 'JWT'});
    const {iat, exp, ...claims} = decode(payload);
    expect(claims).toEqual({iss: 'issuer-1', aud: 'appstoreconnect-v1'});
    expect(iat).toBeGreaterThan(startedAt + 45 * 60);
    expect(exp - iat).toBeLessThanOrEqual(20 * 60);
    expect(
      verify(
        'sha256',
        Buffer.from(`${header}.${payload}`),
        {key: publicKey, dsaEncoding: 'ieee-p1363'},
        Buffer.from(signature, 'base64url'),
      ),
    ).toBe(true);
  });

  it.each(['FAILED', 'INVALID'])('fails when processing ends as %s', async state => {
    apple.processingStates = ['PROCESSING', state];

    await expect(run()).rejects.toThrow(state);
    expect(apple.changes).toEqual([]);
  });

  it('stops waiting for a build that Apple never finishes processing', async () => {
    apple.processingStates = ['PROCESSING'];

    await expect(run()).rejects.toThrow("hasn't processed build 202701011200 after 90 minutes");
  });

  it.each(['WAITING_FOR_BETA_REVIEW', 'IN_BETA_REVIEW', 'BETA_APPROVED', 'IN_BETA_TESTING'])(
    "doesn't submit a build again when it's %s, but adds it to the groups it lacks",
    async state => {
      apple.externalState = state;
      apple.groupIdsWithBuild = ['internal'];

      await run();

      expect(apple.dataOf(SUBMISSION)).toBeUndefined();
      expect(apple.dataOf(BETA_DETAIL)?.attributes).toEqual({autoNotifyEnabled: true});
      expect(apple.dataOf(GROUPS)).toEqual([{type: 'betaGroups', id: 'external'}]);
    },
  );

  it('changes nothing when testers already have the build', async () => {
    apple.externalState = 'IN_BETA_TESTING';
    apple.isAutoNotifyEnabled = true;
    apple.localizations = [{id: 'en', locale: 'en-US', whatsNew: 'Written by hand'}];
    apple.groupIdsWithBuild = ['internal', 'external'];

    await run();

    expect(apple.changes).toEqual([]);
  });

  it.each(['MISSING_EXPORT_COMPLIANCE', 'BETA_REJECTED', 'PROCESSING_EXCEPTION'])(
    'fails when the build is %s, which needs someone to act',
    async state => {
      apple.externalState = state;

      await expect(run()).rejects.toThrow(state);
      expect(apple.changes).toEqual([]);
    },
  );

  it('leaves out the internal groups that get every build by themselves', async () => {
    apple.groups = [ALL_BUILDS_GROUP, EXTERNAL_GROUP];

    await run();

    expect(apple.dataOf(GROUPS)).toEqual([{type: 'betaGroups', id: 'external'}]);
  });

  it("writes What to Test in the app's main language when the build has none", async () => {
    apple.localizations = [];

    await run();

    expect(apple.dataOf('POST /v1/betaBuildLocalizations')?.attributes).toEqual({
      locale: 'en-US',
      whatsNew: WHAT_TO_TEST,
    });
  });

  it("fails with Apple's explanation", async () => {
    apple.failures.set(
      SUBMISSION,
      Response.json(
        {
          errors: [
            {status: '422', code: 'EXAMPLE', title: 'Refused', detail: 'Add a description.'},
          ],
        },
        {status: 422},
      ),
    );

    await expect(run()).rejects.toThrow(/betaAppReviewSubmissions with 422.*Add a description\./s);
  });

  it('keeps waiting when Apple is briefly unavailable', async () => {
    apple.failures.set('GET /v1/builds', new Response('Bad gateway', {status: 502}));

    await run();

    expect(apple.dataOf(GROUPS)).toHaveLength(2);
  });
});
