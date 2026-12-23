import {type NativeModule, requireOptionalNativeModule} from 'expo';

/**
 * Google's Cast SDKs for iOS and Android, for as much as the app needs: to open its receiver page
 * on a TV, and hand it a message. The session with the TV then goes on or ends without the app.
 */
declare class GoogleCastModule extends NativeModule {
  /** Resolves with whether this device can cast: on Android, whether it has Google Play services */
  isAvailable(): Promise<boolean>;
  /**
   * Shows Google's list of the TVs around, and opens the receiver page of the Cast app on the one the
   * User picks. Resolves with the TV's name once the page shows, or at once when it already does, and
   * with null when the User closes the list. On iOS, the first call asks for access to the local
   * network
   */
  connect(castAppId: string): Promise<string | null>;
  /** Sends a message to the receiver page, on one of the channels it listens on */
  sendMessage(namespace: string, message: string): Promise<void>;
  /** Closes the receiver page */
  endSession(): Promise<void>;
}

/** The module, or null in builds without it: those for Apple TVs, and those older than it. */
export const googleCast = requireOptionalNativeModule<GoogleCastModule>('GoogleCast');
