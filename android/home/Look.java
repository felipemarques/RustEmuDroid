package org.rustemudroid.home;

import android.content.Context;
import android.content.SharedPreferences;
import android.graphics.Typeface;

/** The accent colour and corner style, shared with the desktop client. */
final class Look {
  static final String ACCENT = "accent", CORNERS = "corners";
  /** Set when the person changes the look here; cleared once the client has it. */
  static final String FROM_HOME = "look_from_home";
  static final String ANGULAR = "angular", ROUNDED = "rounded";
  static final String[] ACCENTS = {"orange", "magenta", "cyan", "violet", "amber", "green"};
  static final int[] COLORS = {0xffff7a3d, 0xffff3d6e, 0xff00e5c8, 0xff8a5cff, 0xffffcc33, 0xff3ddc97};
  /** Page background, and the ink of text on an accent fill. */
  static final int BG = 0xff0b0d11, INK = 0xff0b0d11;
  static final int TEXT = 0xffeef1f5, SOFT = 0xffc9d0da, MUTED = 0xff9aa5b4, IDLE = 0xff8792a2;
  /** Translucent panels and their thin border. */
  static final int GLASS = 0x9e161a22, LINE = 0x14ffffff;

  final String accentName;
  final int accent;
  final boolean angular;

  private Look(String accentName, boolean angular) {
    this.accentName = accentName;
    this.accent = COLORS[index(accentName)];
    this.angular = angular;
  }

  static Look read(SharedPreferences preferences) {
    String accent = preferences.getString(ACCENT, ACCENTS[0]);
    return new Look(validAccent(accent) ? accent : ACCENTS[0],
        !ROUNDED.equals(preferences.getString(CORNERS, ANGULAR)));
  }

  String cornersName() {
    return angular ? ANGULAR : ROUNDED;
  }

  static boolean validAccent(String name) {
    return index(name) >= 0;
  }

  static boolean validCorners(String name) {
    return ANGULAR.equals(name) || ROUNDED.equals(name);
  }

  static int index(String name) {
    for (int i = 0; i < ACCENTS.length; i++)
      if (ACCENTS[i].equals(name))
        return i;
    return -1;
  }

  /**
   * The mascot in the accent: its shell recoloured by the desktop client's
   * own code (`src/ui/brand.rs`), which also checks these pictures.
   */
  int brand() {
    switch (accentName) {
      case "magenta": return R.drawable.brand_magenta;
      case "cyan": return R.drawable.brand_cyan;
      case "violet": return R.drawable.brand_violet;
      case "amber": return R.drawable.brand_amber;
      case "green": return R.drawable.brand_green;
      default: return R.drawable.brand;
    }
  }

  /** The accent as text on a dark panel, lightened until it reads at 4.5:1. */
  int accentText() {
    int color = accent;
    for (int step = 0; step < 10 && contrast(color, 0xff262b35) < 4.5; step++)
      color = mix(color, 0xffffffff, 0.12f);
    return color;
  }

  static double contrast(int a, int b) {
    double x = luminance(a), y = luminance(b);
    return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
  }

  static double luminance(int color) {
    return 0.2126 * channel((color >> 16) & 0xff) + 0.7152 * channel((color >> 8) & 0xff)
        + 0.0722 * channel(color & 0xff);
  }

  private static double channel(int value) {
    double c = value / 255.0;
    return c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
  }

  static int mix(int a, int b, float t) {
    int r = Math.round(((a >> 16) & 0xff) * (1 - t) + ((b >> 16) & 0xff) * t);
    int g = Math.round(((a >> 8) & 0xff) * (1 - t) + ((b >> 8) & 0xff) * t);
    int bl = Math.round((a & 0xff) * (1 - t) + (b & 0xff) * t);
    return 0xff000000 | r << 16 | g << 8 | bl;
  }

  static int alpha(int color, float alpha) {
    return Math.round(Math.max(0, Math.min(1, alpha)) * 255) << 24 | (color & 0xffffff);
  }

  /** The fonts shipped in the APK (SIL Open Font License, see assets/fonts). */
  static final class Fonts {
    private static Typeface display, body, strong;

    static synchronized Typeface display(Context context) {
      if (display == null)
        display = load(context, "fonts/SpaceGrotesk-Bold.ttf", Typeface.DEFAULT_BOLD);
      return display;
    }

    static synchronized Typeface body(Context context) {
      if (body == null)
        body = load(context, "fonts/Inter-Regular.ttf", Typeface.DEFAULT);
      return body;
    }

    static synchronized Typeface strong(Context context) {
      if (strong == null)
        strong = load(context, "fonts/Inter-SemiBold.ttf",
            Typeface.create("sans-serif-medium", Typeface.NORMAL));
      return strong;
    }

    private static Typeface load(Context context, String path, Typeface fallback) {
      try {
        return Typeface.createFromAsset(context.getAssets(), path);
      } catch (RuntimeException missing) {
        return fallback;
      }
    }
  }
}
