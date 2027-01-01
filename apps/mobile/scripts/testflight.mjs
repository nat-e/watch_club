// Gives a build that was uploaded to App Store Connect to TestFlight's testers, through Apple's API:
// https://developer.apple.com/documentation/appstoreconnectapi
//
// It runs with Apple's key, so it must never load a package.
import {sign} from 'node:crypto';

const API_URL = 'https://api.appstoreconnect.apple.com';

/** The lifetime of a token. Apple refuses those that live longer than 20 minutes. */
const TOKEN_LIFETIME_SECONDS = 10 * 60;

/** The longest wait for Apple to process a build, which usually takes minutes, and sometimes an hour. */
const MAX_PROCESSING_MINUTES = 90;
const POLL_INTERVAL_MS = 30_000;

const MAX_READ_ATTEMPTS = 5;

/** The external states of a build that Apple already reviewed, or is about to. */
const SUBMITTED_STATES = new Set([
  'WAITING_FOR_BETA_REVIEW',
  'IN_BETA_REVIEW',
  'BETA_APPROVED',
  'READY_FOR_BETA_TESTING',
  'IN_BETA_TESTING',
]);

/**
 * Adds a build to all of its app's tester groups, once Apple has processed it, and submits it to
 * TestFlight App Review. It doesn't wait for the review: external testers get the build by themselves
 * once it's approved.
 *
 * It only does what's missing, so it can run again on the same build. Throws with Apple's own
 * explanation when Apple refuses something, or when the build needs someone to act.
 *
 * - `build`: the app's `bundleId`, its `version`, and the build's `number`
 * - `whatToTest`: what testers read about the build, unless it already has such a text
 * - `apiKey`: an App Store Connect API team key: its `id`, its `issuerId` and its `privateKey`, a .p8
 *   file's content
 */
export async function giveBuildToTesters({build, whatToTest, apiKey}) {
  const api = createApiClient(apiKey);
  const app = await findApp(api, build.bundleId);
  const {buildId, betaDetail} = await waitUntilProcessed(api, app.id, build);

  const state = betaDetail.attributes.externalBuildState;
  const isReadyToSubmit = state === 'READY_FOR_BETA_SUBMISSION';
  if (!(isReadyToSubmit || SUBMITTED_STATES.has(state))) {
    throw new Error(
      `Testers can't get build ${build.number}, as its state is ${state}: see it in App Store Connect`,
    );
  }

  // Too late to turn it on: testers wouldn't get the build, and Apple would refuse Notify Testers
  if (state === 'BETA_APPROVED' && !betaDetail.attributes.autoNotifyEnabled) {
    throw new Error(
      `Apple approved build ${build.number} without automatic notification: click Notify Testers in App Store Connect, then run this again`,
    );
  }

  // Before the review, which can be instant. Without it, an approved build waits for someone to click
  // Notify Testers
  if (!betaDetail.attributes.autoNotifyEnabled) {
    await api.patch(betaDetail, {autoNotifyEnabled: true});
  }
  await describeWhatToTest(api, {buildId, whatToTest, mainLocale: app.attributes.primaryLocale});

  // Before the submission, so that neither an instant approval nor a refusal leaves a group without
  // the build
  await addToAllGroups(api, app.id, buildId);

  if (isReadyToSubmit) {
    await api.post('/v1/betaAppReviewSubmissions', {
      type: 'betaAppReviewSubmissions',
      relationships: {build: {data: {type: 'builds', id: buildId}}},
    });
    console.log('Submitted the build to TestFlight App Review');
  } else {
    console.log(`The build was already submitted to TestFlight App Review: ${state}`);
  }
}

async function findApp(api, bundleId) {
  const apps = await api.get('/v1/apps', {'filter[bundleId]': bundleId});
  const app = apps.find(({attributes}) => attributes.bundleId === bundleId);
  if (app === undefined) {
    throw new Error(`App Store Connect has no app ${bundleId} that this key can use`);
  }
  return app;
}

/** Waits until Apple has processed the build, and returns its ID and its TestFlight details. */
async function waitUntilProcessed(api, appId, {version, number}) {
  const deadline = Date.now() + MAX_PROCESSING_MINUTES * 60_000;
  console.log(`Waiting for Apple to process build ${number} of version ${version}`);

  while (Date.now() < deadline) {
    // Apple doesn't list the build right after its upload
    const [build] = await api.get('/v1/builds', {
      'filter[app]': appId,
      'filter[preReleaseVersion.version]': version,
      'filter[preReleaseVersion.platform]': 'IOS',
      'filter[version]': number,
      'filter[processingState]': 'PROCESSING,FAILED,INVALID,VALID',
    });
    const processingState = build?.attributes.processingState;

    if (processingState === 'FAILED' || processingState === 'INVALID') {
      throw new Error(
        `Apple couldn't process build ${number}, which is ${processingState}: its email to the team says why`,
      );
    }

    if (processingState === 'VALID') {
      // TestFlight can take a little longer than the build itself
      const betaDetail = await api.get(`/v1/builds/${build.id}/buildBetaDetail`);
      const {internalBuildState, externalBuildState} = betaDetail.attributes;
      if (internalBuildState !== 'PROCESSING' && externalBuildState !== 'PROCESSING') {
        return {buildId: build.id, betaDetail};
      }
    }

    await sleep(POLL_INTERVAL_MS);
  }

  throw new Error(
    `Apple hasn't processed build ${number} after ${MAX_PROCESSING_MINUTES} minutes: run this again once App Store Connect shows it`,
  );
}

/**
 * Fills in the build's "What to Test", in each of its languages that has none, or in the app's main
 * one when the build has no language yet.
 */
async function describeWhatToTest(api, {buildId, whatToTest, mainLocale}) {
  const localizations = await api.get(`/v1/builds/${buildId}/betaBuildLocalizations`, {
    limit: 200,
  });

  for (const localization of localizations) {
    if (!localization.attributes.whatsNew) {
      await api.patch(localization, {whatsNew: whatToTest});
    }
  }

  if (localizations.length === 0) {
    await api.post('/v1/betaBuildLocalizations', {
      type: 'betaBuildLocalizations',
      attributes: {locale: mainLocale, whatsNew: whatToTest},
      relationships: {build: {data: {type: 'builds', id: buildId}}},
    });
  }
}

async function addToAllGroups(api, appId, buildId) {
  const groups = await api.get('/v1/betaGroups', {'filter[app]': appId, limit: 200});
  const groupsWithBuild = await api.get('/v1/betaGroups', {
    'filter[builds]': buildId,
    limit: 200,
  });

  const groupIdsWithBuild = new Set(groupsWithBuild.map(({id}) => id));
  const missingGroups = groups.filter(({id, attributes}) => {
    // Apple gives these groups every build, and refuses to add one
    const getsEveryBuild = attributes.isInternalGroup && attributes.hasAccessToAllBuilds;
    return !(getsEveryBuild || groupIdsWithBuild.has(id));
  });

  if (missingGroups.length > 0) {
    await api.post(
      `/v1/builds/${buildId}/relationships/betaGroups`,
      missingGroups.map(({id}) => ({type: 'betaGroups', id})),
    );
  }
  // Without the groups' names, as anyone can read the workflow's logs
  console.log(`Added the build to ${missingGroups.length} of the app's ${groups.length} groups`);
}

/** Creates a client of Apple's API, which signs in with the key and returns the data of the answers. */
function createApiClient(apiKey) {
  async function send(method, path, data) {
    const request = `${method} ${path}`;
    const token = createToken(apiKey);

    let response;
    let body;
    try {
      response = await fetch(`${API_URL}${path}`, {
        method,
        headers: {authorization: `Bearer ${token}`, 'content-type': 'application/json'},
        body: data && JSON.stringify({data}),
      });
      body = await response.text();
    } catch (cause) {
      throw new ApiUnavailableError(`${request} got no answer from Apple`, {cause});
    }

    if (!response.ok) {
      // The body has Apple's explanation, sometimes with the details of related errors
      const message = `Apple answered ${request} with ${response.status}: ${body}`;
      const isUnavailable = response.status === 429 || response.status >= 500;
      throw isUnavailable ? new ApiUnavailableError(message) : new Error(message);
    }
    return body === '' ? undefined : JSON.parse(body).data;
  }

  return {
    /**
     * Returns the resource at a path, or the list of them. It tries again when the API is briefly
     * unavailable, as waiting for a build takes many requests.
     */
    async get(path, query) {
      const pathWithQuery = query ? `${path}?${new URLSearchParams(query)}` : path;
      for (let attempt = 1; ; attempt++) {
        try {
          return await send('GET', pathWithQuery);
        } catch (error) {
          if (!(error instanceof ApiUnavailableError) || attempt === MAX_READ_ATTEMPTS) {
            throw error;
          }
          console.log(`${error.message}\nTrying again`);
          await sleep(POLL_INTERVAL_MS);
        }
      }
    },

    /** Changes some attributes of a resource that Apple returned. */
    async patch({type, id}, attributes) {
      await send('PATCH', `/v1/${type}/${id}`, {type, id, attributes});
    },

    /** Creates a resource, or adds links between resources. */
    async post(path, data) {
      await send('POST', path, data);
    },
  };
}

/** Creates a token for one request, so that none expires while we wait for Apple. */
function createToken({id, issuerId, privateKey}) {
  const issuedAt = Math.floor(Date.now() / 1000);
  const header = {alg: 'ES256', kid: id, typ: 'JWT'};
  const payload = {
    iss: issuerId,
    iat: issuedAt,
    exp: issuedAt + TOKEN_LIFETIME_SECONDS,
    aud: 'appstoreconnect-v1',
  };

  const unsignedToken = [header, payload]
    .map(part => Buffer.from(JSON.stringify(part)).toString('base64url'))
    .join('.');
  // JWTs use this signature format, rather than OpenSSL's
  const signature = sign('sha256', Buffer.from(unsignedToken), {
    key: privateKey,
    dsaEncoding: 'ieee-p1363',
  });
  return `${unsignedToken}.${signature.toString('base64url')}`;
}

/** A request that may work later: Apple didn't answer, was overloaded or had an error of its own. */
class ApiUnavailableError extends Error {}

function sleep(milliseconds) {
  return new Promise(resolve => setTimeout(resolve, milliseconds));
}
