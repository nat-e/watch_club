import assert from 'node:assert/strict';
import {generateKeyPairSync, verify} from 'node:crypto';
import {afterEach, beforeEach, describe, it, mock} from 'node:test';
import {setImmediate} from 'node:timers/promises';
import {giveBuildToTesters} from '../testflight.mjs';

const {privateKey, publicKey} = generateKeyPairSync('ec', {namedCurve: 'P-256'});

const BUILD = {bundleId: 'com.example.app', version: '1.2.0', number: '202701011200'};
const WHAT_TO_TEST = 'See what is new: https://example.com/v1.2.0';

const INTERNAL_GROUP = {id: 'internal', isInternalGroup: true, hasAccessToAllBuilds: false};
const EXTERNAL_GROUP = {id: 'external', isInternalGroup: false};
const ALL_BUILDS_GROUP = {id: 'all-builds', isInternalGroup: true, hasAccessToAllBuilds: true};

const SUBMISSION = 'POST /v1/betaAppReviewSubmissions';
const GROUPS = 'POST /v1/builds/build-1/relationships/betaGroups';
const BETA_DETAIL = 'PATCH /v1/buildBetaDetails/detail-1';

/** A stand-in for Apple's API with one app and its build, which a test sets up as it needs. */
class FakeAppStoreConnect {
  /** The states that Apple lists the build with, one per request. The last one stays. */
  processingStates = ['VALID'];
  internalState = 'IN_BETA_TESTING';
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
    assert.equal(origin, 'https://api.appstoreconnect.apple.com');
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
        assert.equal(query.get('filter[app]'), 'app-1');
        assert.equal(query.get('filter[version]'), BUILD.number);
        assert.equal(query.get('filter[preReleaseVersion.version]'), BUILD.version);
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
          internalBuildState: this.internalState,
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
  let isDone = false;
  const result = giveBuildToTesters({
    build: BUILD,
    whatToTest: WHAT_TO_TEST,
    apiKey: {
      id: 'key-1',
      issuerId: 'issuer-1',
      privateKey: privateKey.export({type: 'pkcs8', format: 'pem'}),
    },
  }).finally(() => {
    isDone = true;
  });

  // Each wait only starts once the previous one is over
  while (!isDone) {
    mock.timers.runAll();
    await Promise.race([result, setImmediate()]);
  }
  await result;
}

let apple;

beforeEach(() => {
  apple = new FakeAppStoreConnect();
  mock.timers.enable({apis: ['setTimeout', 'Date'], now: Date.now()});
  mock.method(globalThis, 'fetch', (url, options) => apple.answer(url, options));
  mock.method(console, 'log', () => undefined);
});

afterEach(() => {
  mock.timers.reset();
  mock.restoreAll();
});

describe('giveBuildToTesters', () => {
  it('waits for Apple to process the build, then adds it to the groups and submits it', async () => {
    apple.processingStates = ['UNLISTED', 'PROCESSING', 'VALID'];

    await run();

    assert.deepEqual(apple.changes, [
      [
        BETA_DETAIL,
        {type: 'buildBetaDetails', id: 'detail-1', attributes: {autoNotifyEnabled: true}},
      ],
      [
        'PATCH /v1/betaBuildLocalizations/en',
        {type: 'betaBuildLocalizations', id: 'en', attributes: {whatsNew: WHAT_TO_TEST}},
      ],
      [
        GROUPS,
        [
          {type: 'betaGroups', id: 'internal'},
          {type: 'betaGroups', id: 'external'},
        ],
      ],
      [
        SUBMISSION,
        {
          type: 'betaAppReviewSubmissions',
          relationships: {build: {data: {type: 'builds', id: 'build-1'}}},
        },
      ],
    ]);
  });

  it('signs each request with a token that Apple accepts, even after a long wait', async () => {
    const startedAt = Date.now() / 1000;
    apple.processingStates = [...Array.from({length: 100}, () => 'PROCESSING'), 'VALID'];

    await run();

    const [header, payload, signature] = apple.tokens.at(-1).split('.');
    const decode = part => JSON.parse(Buffer.from(part, 'base64url').toString());
    assert.deepEqual(decode(header), {alg: 'ES256', kid: 'key-1', typ: 'JWT'});
    const {iat, exp, ...claims} = decode(payload);
    assert.deepEqual(claims, {iss: 'issuer-1', aud: 'appstoreconnect-v1'});
    assert.ok(iat > startedAt + 45 * 60);
    assert.ok(exp - iat <= 20 * 60);
    assert.ok(
      verify(
        'sha256',
        Buffer.from(`${header}.${payload}`),
        {key: publicKey, dsaEncoding: 'ieee-p1363'},
        Buffer.from(signature, 'base64url'),
      ),
    );
  });

  for (const state of ['FAILED', 'INVALID']) {
    it(`fails when processing ends as ${state}`, async () => {
      apple.processingStates = ['PROCESSING', state];

      await assert.rejects(run(), new RegExp(state));
      assert.deepEqual(apple.changes, []);
    });
  }

  for (const state of ['internalState', 'externalState']) {
    it(`waits while TestFlight still processes the build, as its ${state} says`, async () => {
      apple[state] = 'PROCESSING';

      await assert.rejects(run(), /hasn't processed build/);
      assert.deepEqual(apple.changes, []);
    });
  }

  it('stops waiting for a build that Apple never finishes processing', async () => {
    apple.processingStates = ['PROCESSING'];

    await assert.rejects(run(), /hasn't processed build 202701011200 after 90 minutes/);
  });

  for (const state of ['WAITING_FOR_BETA_REVIEW', 'IN_BETA_REVIEW', 'IN_BETA_TESTING']) {
    it(`doesn't submit a build again when it's ${state}, but adds it to the groups it lacks`, async () => {
      apple.externalState = state;
      apple.groupIdsWithBuild = ['internal'];

      await run();

      assert.equal(apple.dataOf(SUBMISSION), undefined);
      assert.deepEqual(apple.dataOf(BETA_DETAIL)?.attributes, {autoNotifyEnabled: true});
      assert.deepEqual(apple.dataOf(GROUPS), [{type: 'betaGroups', id: 'external'}]);
    });
  }

  it('asks to notify testers by hand when approved without automatic notification', async () => {
    apple.externalState = 'BETA_APPROVED';

    await assert.rejects(run(), /click Notify Testers/);
    assert.deepEqual(apple.changes, []);
  });

  it("adds an approved build to the groups it lacks when it's set to notify testers", async () => {
    apple.externalState = 'BETA_APPROVED';
    apple.isAutoNotifyEnabled = true;

    await run();

    assert.equal(apple.dataOf(SUBMISSION), undefined);
    assert.equal(apple.dataOf(GROUPS).length, 2);
  });

  it('changes nothing when testers already have the build', async () => {
    apple.externalState = 'IN_BETA_TESTING';
    apple.isAutoNotifyEnabled = true;
    apple.localizations = [{id: 'en', locale: 'en-US', whatsNew: 'Written by hand'}];
    apple.groupIdsWithBuild = ['internal', 'external'];

    await run();

    assert.deepEqual(apple.changes, []);
  });

  for (const state of ['MISSING_EXPORT_COMPLIANCE', 'BETA_REJECTED', 'PROCESSING_EXCEPTION']) {
    it(`fails when the build is ${state}, which needs someone to act`, async () => {
      apple.externalState = state;

      await assert.rejects(run(), new RegExp(state));
      assert.deepEqual(apple.changes, []);
    });
  }

  it('leaves out the internal groups that get every build by themselves', async () => {
    apple.groups = [ALL_BUILDS_GROUP, EXTERNAL_GROUP];

    await run();

    assert.deepEqual(apple.dataOf(GROUPS), [{type: 'betaGroups', id: 'external'}]);
  });

  it("writes What to Test in the app's main language when the build has none", async () => {
    apple.localizations = [];

    await run();

    assert.deepEqual(apple.dataOf('POST /v1/betaBuildLocalizations')?.attributes, {
      locale: 'en-US',
      whatsNew: WHAT_TO_TEST,
    });
  });

  it("fails with Apple's explanation when it refuses the submission, with the build in the groups", async () => {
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

    await assert.rejects(run(), /betaAppReviewSubmissions with 422.*Add a description\./s);
    assert.equal(apple.dataOf(GROUPS).length, 2);
  });

  it('keeps waiting when Apple is briefly unavailable', async () => {
    apple.failures.set('GET /v1/builds', new Response('Bad gateway', {status: 502}));

    await run();

    assert.equal(apple.dataOf(GROUPS).length, 2);
  });
});
