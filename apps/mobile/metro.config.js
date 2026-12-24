const http = require('node:http');
const path = require('node:path');
const {getSentryExpoConfig} = require('@sentry/react-native/metro');
const {withUniwindConfig} = require('uniwind/metro');

// Expo's config, with the debug IDs that match Sentry's stack traces to the source maps. Sentry's
// middleware, which shows the source of stack traces in development, would replace the one below
const config = getSentryExpoConfig(__dirname, {enableSourceContextInDevelopment: false});
// The app in development finds the API at the address it loaded from: see `src/session-store.ts`.
// Expo's Metro takes no other middleware, though Metro deprecates this option.
config.server.enhanceMiddleware = metro => (request, response, next) => {
  if (request.url.startsWith('/api/')) {
    forwardApi(request, response);
  } else {
    metro(request, response, next);
  }
};

// Lets `await import()` work in development: the device starts React Native's client for reloads,
// while Expo's code that loads an imported module expects its own to have started. Expo swaps the
// first for the second by React Native's path, but doesn't find it under react-native-tvos.
// TODO: drop once Expo swaps it when react-native is an alias. https://github.com/expo/expo/issues/43627
// is the same crash
const EXPO_HMR_CLIENT = path.join(
  path.dirname(require.resolve('expo/package.json')),
  'build/async-require/hmr.js',
);
config.resolver.resolveRequest = (context, moduleName, platform) => {
  const resolution = context.resolveRequest(context, moduleName, platform);
  const isReactNativeHmrClient =
    resolution.type === 'sourceFile' &&
    resolution.filePath.endsWith('/react-native-tvos/Libraries/Utilities/HMRClient.js');
  return context.dev && isReactNativeHmrClient
    ? {type: 'sourceFile', filePath: EXPO_HMR_CLIENT}
    : resolution;
};

module.exports = withUniwindConfig(config, {
  cssEntryFile: './src/global.css',
  dtsFile: './src/uniwind-types.d.ts',
});

/** Forwards API calls to the server that `pnpm dev` runs on PORT, as the web app's dev server does. */
function forwardApi(request, response) {
  const forwarded = http.request(
    {
      host: '127.0.0.1',
      port: process.env.PORT,
      method: request.method,
      path: request.url,
      headers: request.headers,
    },
    answer => {
      response.writeHead(answer.statusCode, answer.headers);
      answer.pipe(response);
    },
  );
  forwarded.on('error', () => {
    if (response.headersSent) {
      response.destroy();
    } else {
      response.writeHead(502).end();
    }
  });
  request.pipe(forwarded);
}
