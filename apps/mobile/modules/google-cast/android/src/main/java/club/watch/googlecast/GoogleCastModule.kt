package club.watch.googlecast

import android.app.Activity
import androidx.mediarouter.app.MediaRouteChooserDialog
import androidx.mediarouter.media.MediaRouter
import com.google.android.gms.cast.CastStatusCodes
import com.google.android.gms.cast.framework.CastContext
import com.google.android.gms.cast.framework.CastSession
import com.google.android.gms.cast.framework.SessionManagerListener
import com.google.android.gms.common.ConnectionResult
import com.google.android.gms.common.GoogleApiAvailability
import expo.modules.kotlin.Promise
import expo.modules.kotlin.exception.CodedException
import expo.modules.kotlin.functions.Coroutine
import expo.modules.kotlin.functions.Queues
import expo.modules.kotlin.modules.Module
import expo.modules.kotlin.modules.ModuleDefinition
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.asExecutor
import kotlinx.coroutines.tasks.await
import kotlinx.coroutines.withContext

/** Google's Cast SDK, which `index.ts` describes. It runs on the main thread, as the SDK asks. */
class GoogleCastModule : Module() {
  override fun definition() = ModuleDefinition {
    Name("GoogleCast")

    AsyncFunction("isAvailable") {
      val context = appContext.reactContext ?: return@AsyncFunction false
      GoogleApiAvailability.getInstance().isGooglePlayServicesAvailable(context) ==
        ConnectionResult.SUCCESS
    }

    AsyncFunction("connect") Coroutine { castAppId: String ->
      withContext(Dispatchers.Main) {
        val activity = appContext.throwingActivity
        val castContext =
          CastContext.getSharedInstance(activity, Dispatchers.IO.asExecutor()).await()
        castContext.setReceiverApplicationId(castAppId)

        val session = castContext.sessionManager.currentCastSession?.takeIf { it.isConnected }
          ?: pickTv(activity, castContext)
        session?.let { it.castDevice?.friendlyName ?: "TV" }
      }
    }

    AsyncFunction("sendMessage") { namespace: String, message: String, promise: Promise ->
      val session = CastContext.getSharedInstance()?.sessionManager?.currentCastSession
        ?: throw CastException("There's no session with a TV")
      session.sendMessage(namespace, message).setResultCallback { status ->
        if (status.isSuccess) {
          promise.resolve()
        } else {
          promise.reject(CastException("The message didn't leave: $status"))
        }
      }
    }.runOnQueue(Queues.MAIN)

    AsyncFunction("endSession") {
      CastContext.getSharedInstance()?.sessionManager?.endCurrentSession(/* stopCasting = */ true)
    }.runOnQueue(Queues.MAIN)
  }
}

private class CastException(message: String) : CodedException(message)

/**
 * Shows Google's list of TVs, and returns the session with the one the User picks once it starts, or
 * null when they close the list.
 */
private suspend fun pickTv(activity: Activity, castContext: CastContext): CastSession? {
  val selector = castContext.mergedSelector ?: return null
  val pick = CompletableDeferred<CastSession?>()

  val listener = object : SessionManagerListener<CastSession> {
    override fun onSessionStarted(session: CastSession, sessionId: String) {
      pick.complete(session)
    }

    override fun onSessionResumed(session: CastSession, wasSuspended: Boolean) {
      pick.complete(session)
    }

    override fun onSessionStartFailed(session: CastSession, error: Int) {
      pick.completeExceptionally(CastException(CastStatusCodes.getStatusCodeString(error)))
    }

    override fun onSessionStarting(session: CastSession) = Unit
    override fun onSessionEnding(session: CastSession) = Unit
    override fun onSessionEnded(session: CastSession, error: Int) = Unit
    override fun onSessionResuming(session: CastSession, sessionId: String) = Unit
    override fun onSessionResumeFailed(session: CastSession, error: Int) = Unit
    override fun onSessionSuspended(session: CastSession, reason: Int) = Unit
  }
  castContext.sessionManager.addSessionManagerListener(listener, CastSession::class.java)

  val router = MediaRouter.getInstance(activity)
  // Still the TV of an old session, when that one lost its connection
  val lastRouteId = router.selectedRoute.id
  val list = MediaRouteChooserDialog(activity)
  list.routeSelector = selector
  list.setOnDismissListener {
    // The TV that the User picked is already selected, and its session starting
    val route = router.selectedRoute
    if (route.id == lastRouteId || !route.matchesSelector(selector)) {
      pick.complete(null)
    }
  }
  list.show()

  try {
    return pick.await()
  } finally {
    list.dismiss()
    castContext.sessionManager.removeSessionManagerListener(listener, CastSession::class.java)
  }
}
