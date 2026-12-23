package com.magnup.app

import android.content.Context
import android.content.res.Configuration
import java.util.Locale

/**
 * The language chosen in the app's Settings (docs/COK-DIL.md §6), for the texts Android
 * shows without the Flutter engine (incoming call, background service). The Flutter side
 * stores it through the `locale` method of `magnup/android`; unset means the device's
 * language. Resources: values/strings.xml (English) and values-<lang>/strings.xml.
 */
object AppLocale {
    private const val PREFS = "magnup_locale"
    private const val KEY = "locale"

    fun set(ctx: Context, tag: String?) {
        val p = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit()
        if (tag.isNullOrBlank()) p.remove(KEY) else p.putString(KEY, tag)
        p.apply()
    }

    /** A context whose resources speak the chosen language. */
    fun context(ctx: Context): Context {
        val tag = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(KEY, null) ?: return ctx
        val conf = Configuration(ctx.resources.configuration)
        conf.setLocale(Locale.forLanguageTag(tag))
        return ctx.createConfigurationContext(conf)
    }
}
