import ExpoModulesCore
import GoogleCast

/// Google's Cast SDK, which `index.ts` describes. All of it runs on the main thread, as the SDK asks.
public class GoogleCastModule: Module {
  /// The last pick, kept as the SDK holds its listeners weakly
  private var tvPick: TvPick?

  public func definition() -> ModuleDefinition {
    Name("GoogleCast")

    AsyncFunction("isAvailable") { true }

    AsyncFunction("connect") { (castAppId: String, promise: Promise) in
      startSdk(castAppId: castAppId)
      let context = GCKCastContext.sharedInstance()
      let sessionManager = context.sessionManager
      if sessionManager.hasConnectedCastSession(), let session = sessionManager.currentCastSession {
        promise.resolve(session.tvName)
        return
      }

      tvPick = TvPick(promise: promise)
      context.presentCastDialog()
    }.runOnQueue(.main)

    AsyncFunction("sendMessage") { (namespace: String, message: String) in
      // The session connects the channel as it adds it. Without a session, the send fails
      let session = GCKCastContext.sharedInstance().sessionManager.currentCastSession
      let channel = GCKCastChannel(namespace: namespace)
      session?.add(channel)
      // A session takes one channel per namespace
      defer { session?.remove(channel) }

      var error: GCKError?
      channel.sendTextMessage(message, error: &error)
      if let error {
        throw error
      }
    }.runOnQueue(.main)

    AsyncFunction("endSession") {
      _ = GCKCastContext.sharedInstance().sessionManager.endSessionAndStopCasting(true)
    }.runOnQueue(.main)
  }

  /// Starts the SDK, unless it runs. It looks for TVs from then on, for which iOS asks the User for
  /// access to the local network: so it waits for the first cast, rather than start with the app.
  private func startSdk(castAppId: String) {
    if GCKCastContext.isSharedInstanceInitialized() {
      return
    }
    let options = GCKCastOptions(discoveryCriteria: GCKDiscoveryCriteria(applicationID: castAppId))
    // The SDK would wait for a tap on its own button
    options.startDiscoveryAfterFirstTapOnCastButton = false
    GCKCastContext.setSharedInstanceWith(options)
  }
}

/// The User's pick of a TV in Google's list, which settles the promise with the TV's name once its
/// session starts, or with null once the User closes the list.
private final class TvPick: NSObject, GCKSessionManagerListener {
  private var promise: Promise?

  init(promise: Promise) {
    self.promise = promise
    super.init()
    GCKCastContext.sharedInstance().sessionManager.add(self)
    NotificationCenter.default.addObserver(
      self, selector: #selector(listDidHide),
      name: .gckuiCastDialogDidHide, object: nil)
  }

  @objc private func listDidHide() {
    // A session is already starting when the User picked a TV
    if GCKCastContext.sharedInstance().sessionManager.connectionState == .disconnected {
      settle { $0.resolve(nil) }
    }
  }

  func sessionManager(_ sessionManager: GCKSessionManager, didStart session: GCKCastSession) {
    settle { $0.resolve(session.tvName) }
  }

  func sessionManager(_ sessionManager: GCKSessionManager, didResumeCastSession session: GCKCastSession) {
    settle { $0.resolve(session.tvName) }
  }

  func sessionManager(
    _ sessionManager: GCKSessionManager, didFailToStart session: GCKCastSession, withError error: Error
  ) {
    settle { $0.reject(error) }
  }

  /// Settles the promise the first time only.
  private func settle(_ settlePromise: (Promise) -> Void) {
    if let promise {
      self.promise = nil
      settlePromise(promise)
    }
  }
}

extension GCKCastSession {
  fileprivate var tvName: String { device.friendlyName ?? "TV" }
}
