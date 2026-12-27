const http = require('node:http');
const {getSentryExpoConfig} = require('@sentry/react-native/metro');
const {withUniwindConfig} = require('uniwind/metro');

// Expo's config, with the debug IDs that match Sentry's stack traces to the source maps. Sentry's
// middleware, which shows the source of stack traces in development, would replace the one below
const config = getSentryExpoConfig(__dirname, {enableSourceContextInDevelopment: false});
// The app in development finds the API at the address it loaded from: see `src/session-store.ts`.
// Expo's Metro takes no other middleware, though Metro deprecates this option.
config.server.enhanceMiddleware = metro => (request, response, next) => {
  forwardApiSockets(request.socket.server);
  if (request.url.startsWith('/api/')) {
    forwardApi(request, response);
  } else {
    metro(request, response, next);
  }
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

/** Those whose sockets are forwarded. */
const FORWARDING_SERVERS = new WeakSet();

/**
 * Forwards the WebSockets of the API too, once: Expo closes those it doesn't know, and its Metro takes no
 * other endpoints. The app always loads over HTTP before it opens one.
 */
function forwardApiSockets(server) {
  if (FORWARDING_SERVERS.has(server)) {
    return;
  }
  FORWARDING_SERVERS.add(server);

  const expoListeners = server.listeners('upgrade');
  server.removeAllListeners('upgrade');
  server.on('upgrade', (request, socket, head) => {
    if (request.url.startsWith('/api/')) {
      forwardApiSocket(request, socket);
      return;
    }
    for (const listener of expoListeners) {
      listener.call(server, request, socket, head);
    }
  });
}

/** Connects the socket to the server's, and ends each one with the other. */
function forwardApiSocket(request, socket) {
  const forwarded = http.request({
    host: '127.0.0.1',
    port: process.env.PORT,
    path: request.url,
    headers: request.headers,
  });
  const end = () => {
    forwarded.destroy();
    socket.destroy();
  };
  forwarded.on('upgrade', (answer, serverSocket, serverHead) => {
    const headers = Object.entries(answer.headers).map(([name, value]) => `${name}: ${value}`);
    socket.write(['HTTP/1.1 101 Switching Protocols', ...headers, '', ''].join('\r\n'));
    socket.write(serverHead);
    serverSocket.pipe(socket).pipe(serverSocket);
    serverSocket.on('error', end).on('close', end);
  });
  // The server refused it, or isn't there
  forwarded.on('response', end).on('error', end);
  socket.on('error', end).on('close', end);
  forwarded.end();
}
