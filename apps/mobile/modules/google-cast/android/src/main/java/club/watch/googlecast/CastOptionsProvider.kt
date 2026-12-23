package club.watch.googlecast

import android.content.Context
import com.google.android.gms.cast.framework.CastOptions
import com.google.android.gms.cast.framework.OptionsProvider

/**
 * The options that the SDK starts with, which it finds through the manifest. The defaults: no media
 * notification, and a TV that plays on once its session ends by itself. `connect` sets the Cast app.
 * The session of an earlier run doesn't resume: it would pick a TV while the User looks at the list.
 */
class CastOptionsProvider : OptionsProvider {
  override fun getCastOptions(context: Context): CastOptions =
    CastOptions.Builder().setResumeSavedSession(false).build()

  override fun getAdditionalSessionProviders(context: Context) = null
}
