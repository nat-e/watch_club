/** Casting from an iPhone or an Android phone, with Google's own SDKs: see `modules/google-cast`. */
import {client} from '@watchclub/api';
import {
  CAST_APP_IDS,
  CAST_NAMESPACE,
  type CastMessage,
} from '@watchclub/core/playback-sessions/cast-app';
import type {CastSender} from '@watchclub/core/playback-sessions/casting';
import {Platform} from 'react-native';
import {googleCast} from '@/modules/google-cast';

/** The way the mobile app reaches TVs. Google's SDK starts at the first cast. */
export const NATIVE_CAST_SENDER: CastSender = {
  isAvailable: async () => {
    // The TV loads WatchClub from this address, and only accepts HTTPS
    const canTvLoadInstance = __DEV__ || instanceUrl().startsWith('https://');
    // An app on a TV has no other TV to cast to
    return (
      googleCast !== null && !Platform.isTV && canTvLoadInstance && (await googleCast.isAvailable())
    );
  },

  connect: async () => {
    const sdk = googleCast;
    const castAppId = __DEV__ ? CAST_APP_IDS.development : CAST_APP_IDS.production;
    const tvName = (await sdk?.connect(castAppId)) ?? null;
    if (sdk === null || tvName === null) {
      return null;
    }

    return {
      tvName,
      sendToken: token => {
        const message: CastMessage = {origin: instanceUrl(), token};
        return sdk.sendMessage(CAST_NAMESPACE, JSON.stringify(message));
      },
      end: () => {
        void sdk.endSession();
      },
    };
  },
};

/** Returns the address of the Instance the User is signed in to. */
function instanceUrl(): string {
  return client.getConfig().baseUrl ?? '';
}
