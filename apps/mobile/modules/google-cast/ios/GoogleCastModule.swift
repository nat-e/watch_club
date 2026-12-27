import ExpoModulesCore
import GoogleCast

/// Google's Cast SDK, which `index.ts` describes. All of it runs on the main thread, as the SDK asks.
public class GoogleCastModule: Module {
  /// The pick that's on, kept as the SDK holds its listeners weakly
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

      tvPick = TvPick(promise: promise) { [weak self] in self?.tvPick = nil }
      context.presentCastDialog()
    }.runOnQueue(.main)

    AsyncFunction("sendMessage") { (namespace: String, message: String) in
      guard GCKCastContext.isSharedInstanceInitialized(),
        let session = GCKCastContext.sharedInstance().sessionManager.currentCastSession
      else {
        throw Exception(name: "NoSession", description: "There's no session with a TV")
      }

      // The session connects the channel as it adds it
      let channel = GCKCastChannel(namespace: namespace)
      session.add(channel)
      // A session takes one channel per namespace
      defer { session.remove(channel) }

      var error: GCKError?
      channel.sendTextMessage(message, error: &error)
      if let error {
        throw error
      }
    }.runOnQueue(.main)

    AsyncFunction("endSession") {
      if GCKCastContext.isSharedInstanceInitialized() {
        GCKCastContext.sharedInstance().sessionManager.endSessionAndStopCasting(true)
      }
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
/// session starts, or with null once the User closes the list or refuses Google's terms.
private final class TvPick: NSObject, GCKSessionManagerListener {
  private var promise: Promise?
  private let onSettled: () -> Void
  private var isListHidden = false

  init(promise: Promise, onSettled: @escaping () -> Void) {
    self.promise = promise
    self.onSettled = onSettled
    super.init()
    GCKCastContext.sharedInstance().sessionManager.add(self)
    NotificationCenter.default.addObserver(
      self, selector: #selector(listDidHide),
      name: .gckuiCastDialogDidHide, object: nil)
  }

  @objc private func listDidHide() {
    isListHidden = true
    // Else a session is starting with the TV that the User picked, or an old one resumes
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
    settle {
      if (error as NSError).code == GCKErrorCode.cancelled.rawValue {
        $0.resolve(nil)
      } else {
        $0.reject(error)
      }
    }
  }

  func sessionManager(
    _ sessionManager: GCKSessionManager, didEnd session: GCKCastSession, withError error: Error?
  ) {
    // An old session that didn't resume: one that the User just picked fails to start instead
    if isListHidden {
      settle { $0.resolve(nil) }
    }
  }

  /// Settles the promise the first time only.
  private func settle(_ settlePromise: (Promise) -> Void) {
    if let promise {
      self.promise = nil
      GCKCastContext.sharedInstance().sessionManager.remove(self)
      NotificationCenter.default.removeObserver(self)
      settlePromise(promise)
      onSettled()
    }
  }
}

extension GCKCastSession {
  fileprivate var tvName: String { device.friendlyName ?? "TV" }
}
