package org.rustemudroid.home;

import android.app.Activity;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;

/** What the desktop client tells Home: its language, and the shared accent and corners. */
public final class HomeLocaleReceiver extends BroadcastReceiver {
  static final String PREFERENCES = "home";
  static final String EXTRA = "locale";
  static final String DEFAULT = "pt-br";
  private static final String ACTION = "org.rustemudroid.home.SET_LOCALE";
  private static final String SYNC_LOOK = "org.rustemudroid.home.SYNC_LOOK";

  @Override
  public void onReceive(Context context, Intent intent) {
    if (SYNC_LOOK.equals(intent.getAction())) {
      syncLook(context, intent);
      return;
    }
    if (!ACTION.equals(intent.getAction()))
      return;
    String locale = intent.getStringExtra(EXTRA);
    if (!DEFAULT.equals(locale) && !"en-us".equals(locale) && !"es-es".equals(locale))
      return;
    SharedPreferences preferences = context.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE);
    boolean saved = locale.equals(preferences.getString(EXTRA, null))
        || preferences.edit().putString(EXTRA, locale).commit();
    if (saved)
      setResultCode(Activity.RESULT_OK);
  }

  /**
   * Takes the client's look, unless the person chose another one in the Theme tab since the
   * last exchange and the client does not force its own. Answers with the look Home shows.
   */
  private void syncLook(Context context, Intent intent) {
    String accent = intent.getStringExtra(Look.ACCENT);
    String corners = intent.getStringExtra(Look.CORNERS);
    if (!Look.validAccent(accent) || !Look.validCorners(corners))
      return;
    boolean force = intent.getBooleanExtra("force", false);
    SharedPreferences preferences = context.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE);
    SharedPreferences.Editor edit = preferences.edit();
    boolean fromHome = preferences.getBoolean(Look.FROM_HOME, false);
    if (force || !fromHome) {
      if (!accent.equals(preferences.getString(Look.ACCENT, null)))
        edit.putString(Look.ACCENT, accent);
      if (!corners.equals(preferences.getString(Look.CORNERS, null)))
        edit.putString(Look.CORNERS, corners);
    }
    // Handed over now: the client saves it and sends it back from here on.
    if (fromHome)
      edit.putBoolean(Look.FROM_HOME, false);
    if (!edit.commit())
      return;
    Look shown = Look.read(preferences);
    setResultData("accent=" + shown.accentName + " corners=" + shown.cornersName());
    setResultCode(Activity.RESULT_OK);
  }
}
