package org.rustemudroid.home;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.*;
import android.content.pm.*;
import android.content.res.ColorStateList;
import android.content.res.Configuration;
import android.content.res.Resources;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.ColorFilter;
import android.graphics.Paint;
import android.graphics.PixelFormat;
import android.graphics.Rect;
import android.graphics.RenderEffect;
import android.graphics.Shader;
import android.graphics.Typeface;
import android.graphics.drawable.*;
import android.os.Build;
import android.os.Bundle;
import android.text.*;
import android.util.TypedValue;
import android.view.*;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputMethodManager;
import android.widget.*;
import java.util.*;
import java.util.concurrent.*;

public final class HomeActivity extends Activity {
  private static final int GAMES = 0, APPS = 1, THEME = 2;
  private static final int[] TINTS = {0xff3c6e8f, 0xff5b4ea0, 0xff9a4a3a, 0xff3f7a5c};
  private static final String SCROLL_LIBRARY = "org.rustemudroid.home.SCROLL_LIBRARY";
  /** Launches from Home: `<component>|n` (how many) and `<component>|t` (last, epoch ms). */
  private static final String PLAYS = "plays";
  private final ExecutorService worker = Executors.newSingleThreadExecutor();
  private final List<Entry> entries = new ArrayList<>(), shown = new ArrayList<>();
  private int tab = GAMES, generation;
  private boolean visible, resumed, enumerated;
  private Future<?> pending;
  private Resources localized;
  private SharedPreferences homePreferences, plays;
  private AlertDialog categoryDialog;
  private Look look;
  private Sizes sizes;
  private final Views.Panel[] railButtons = new Views.Panel[3];
  private final Art.Glyph[] railGlyphs = new Art.Glyph[3];
  private final View[] railMarks = new View[3];
  private TextView kicker, heading;
  private View searchBox;
  private EditText search;
  private ScrollView scroller;
  private LinearLayout content;
  private EmptyLibraryView empty;
  private final BroadcastReceiver libraryWheel = new BroadcastReceiver() {
    @Override
    public void onReceive(Context context, Intent intent) {
      if (!SCROLL_LIBRARY.equals(intent.getAction()) || !resumed || !hasWindowFocus()
          || scroller == null || scroller.getVisibility() != View.VISIBLE
          || categoryDialog != null && categoryDialog.isShowing())
        return;
      int fraction = Math.max(-30000, Math.min(30000, intent.getIntExtra("distance", 0)));
      int pixels = Math.round(scroller.getHeight() * (fraction / 10000f));
      if (pixels != 0)
        scroller.scrollBy(0, pixels);
      setResultCode(Activity.RESULT_OK);
    }
  };
  private final SharedPreferences.OnSharedPreferenceChangeListener preferencesChanged =
      (prefs, key) -> {
        if (HomeLocaleReceiver.EXTRA.equals(key)) {
          localize();
          rebuild();
        } else if (Look.ACCENT.equals(key) || Look.CORNERS.equals(key)) {
          rebuild();
        }
      };
  private final BroadcastReceiver packages = new BroadcastReceiver() {
    @Override
    public void onReceive(Context context, Intent intent) {
      reload();
    }
  };

  private static final class Entry {
    final ComponentName component;
    final String name;
    final boolean game, banner;
    final Drawable art;
    final int tint;
    Entry(ComponentName component, String name, boolean game, Drawable art, boolean banner, int tint) {
      this.component = component;
      this.name = name;
      this.game = game;
      this.art = art;
      this.banner = banner;
      this.tint = tint;
    }
  }

  /** Sizes in dp for this screen: phones and short landscape windows get a compact layout. */
  private static final class Sizes {
    final boolean compact, stacked;
    final int rail, railItem, top, end, bottom, start, gap, heading, hero, heroName, heroV, heroH,
        heroArt, gameColumn, appColumn, icon, search, button;
    Sizes(Configuration config) {
      int w = config.screenWidthDp, h = config.screenHeightDp;
      compact = w < 600 || h < 440;
      rail = compact ? 60 : 76;
      railItem = compact ? 44 : 52;
      top = compact ? 12 : 22;
      end = compact ? 14 : 30;
      bottom = compact ? 12 : 24;
      start = compact ? 14 : 26;
      gap = compact ? 12 : 18;
      int main = w - rail - start - end;
      // The search box goes under the title when both do not fit side by side.
      stacked = main < 560;
      heading = compact ? 21 : 26;
      hero = compact ? clamp(Math.round(h * 0.36f), 150, 210) : clamp(Math.round(h * 0.4f), 190, 250);
      heroName = compact ? (hero >= 190 && main >= 420 ? 32 : 26) : hero >= 230 ? 46 : 36;
      // The game's icon on the right leaves at least two thirds of the panel to its name.
      heroArt = Math.min(Math.round(hero * 0.56f), Math.round(main * 0.3f));
      heroV = compact ? 16 : 30;
      heroH = compact ? 18 : 34;
      gameColumn = compact ? 128 : 180;
      appColumn = compact ? 84 : 96;
      icon = compact ? 54 : 62;
      search = compact ? 40 : 44;
      button = compact ? 42 : 48;
    }

    private static int clamp(int value, int low, int high) {
      return Math.max(low, Math.min(high, value));
    }
  }

  @Override
  public void onCreate(Bundle state) {
    super.onCreate(state);
    homePreferences = getSharedPreferences(HomeLocaleReceiver.PREFERENCES, MODE_PRIVATE);
    plays = getSharedPreferences(PLAYS, MODE_PRIVATE);
    getWindow().setStatusBarColor(Look.BG);
    getWindow().setNavigationBarColor(Look.BG);
    getWindow().addFlags(WindowManager.LayoutParams.FLAG_FULLSCREEN);
    tab = state != null ? state.getInt("tab", GAMES)
                        : getIntent().getBooleanExtra("apps", false) ? APPS : GAMES;
    homePreferences.registerOnSharedPreferenceChangeListener(preferencesChanged);
    localize();
    build(state == null ? "" : state.getString("search", ""));
  }

  @Override
  protected void onNewIntent(Intent intent) {
    super.onNewIntent(intent);
    setIntent(intent);
    showTab(intent.getBooleanExtra("apps", false) ? APPS : GAMES, true);
  }
  @Override
  protected void onSaveInstanceState(Bundle out) {
    super.onSaveInstanceState(out);
    out.putInt("tab", tab);
    out.putString("search", search.getText().toString());
  }
  @Override
  protected void onStart() {
    super.onStart();
    visible = true;
    IntentFilter filter = new IntentFilter();
    filter.addAction(Intent.ACTION_PACKAGE_ADDED);
    filter.addAction(Intent.ACTION_PACKAGE_REMOVED);
    filter.addAction(Intent.ACTION_PACKAGE_CHANGED);
    filter.addDataScheme("package");
    registerReceiver(packages, filter);
    reload();
  }
  @Override
  protected void onStop() {
    visible = false;
    generation++;
    if (pending != null)
      pending.cancel(true);
    unregisterReceiver(packages);
    super.onStop();
  }
  @Override
  protected void onResume() {
    super.onResume();
    resumed = true;
    registerReceiver(libraryWheel, new IntentFilter(SCROLL_LIBRARY), "android.permission.DUMP", null);
    updateEmptyState();
  }

  @Override
  protected void onPause() {
    resumed = false;
    unregisterReceiver(libraryWheel);
    updateEmptyState();
    super.onPause();
  }

  @Override
  public void onWindowFocusChanged(boolean hasFocus) {
    super.onWindowFocusChanged(hasFocus);
    updateEmptyState();
  }

  @Override
  protected void onDestroy() {
    homePreferences.unregisterOnSharedPreferenceChangeListener(preferencesChanged);
    if (categoryDialog != null)
      categoryDialog.dismiss();
    worker.shutdownNow();
    super.onDestroy();
  }

  private void localize() {
    Configuration config = new Configuration(getResources().getConfiguration());
    String tag = homePreferences.getString(HomeLocaleReceiver.EXTRA, HomeLocaleReceiver.DEFAULT);
    config.setLocale(Locale.forLanguageTag(tag));
    localized = createConfigurationContext(config).getResources();
  }

  private void rebuild() {
    build(search == null ? "" : search.getText().toString());
  }

  /** Builds the page for the current language, look and screen size. */
  private void build(String query) {
    if (categoryDialog != null)
      categoryDialog.dismiss();
    look = Look.read(homePreferences);
    sizes = new Sizes(getResources().getConfiguration());
    FrameLayout stage = new FrameLayout(this);
    stage.setBackground(new Art.Backdrop(look.accent));
    stage.setFocusableInTouchMode(true);
    LinearLayout row = new LinearLayout(this);
    stage.addView(row, -1, -1);
    row.addView(rail(), px(sizes.rail), -1);
    LinearLayout main = new LinearLayout(this);
    main.setOrientation(LinearLayout.VERTICAL);
    main.setPadding(px(sizes.start), px(sizes.top), px(sizes.end), 0);
    row.addView(main, new LinearLayout.LayoutParams(0, -1, 1));
    main.addView(header(query), -1, -2);
    FrameLayout body = new FrameLayout(this);
    LinearLayout.LayoutParams bodyParams = new LinearLayout.LayoutParams(-1, 0, 1);
    bodyParams.topMargin = px(sizes.gap);
    main.addView(body, bodyParams);
    scroller = new ScrollView(this);
    scroller.setClipToPadding(false);
    scroller.setPadding(0, 0, 0, px(sizes.bottom));
    scroller.setVerticalScrollBarEnabled(false);
    content = new LinearLayout(this);
    content.setOrientation(LinearLayout.VERTICAL);
    scroller.addView(content, -1, -2);
    body.addView(scroller, -1, -1);
    empty = new EmptyLibraryView(this, Look.MUTED, look.brand());
    body.addView(empty, new FrameLayout.LayoutParams(-1, -1));
    setContentView(stage);
    showTab(tab, false);
  }

  private View rail() {
    LinearLayout rail = new LinearLayout(this);
    rail.setOrientation(LinearLayout.VERTICAL);
    rail.setGravity(Gravity.CENTER_HORIZONTAL);
    rail.setPadding(0, px(sizes.compact ? 12 : 18), 0, px(12));
    rail.setBackground(new RailBackground(px(1)));
    ImageView mascot = new ImageView(this);
    mascot.setImageResource(look.brand());
    mascot.setScaleType(ImageView.ScaleType.FIT_CENTER);
    mascot.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
    int brand = px(sizes.compact ? 30 : 36);
    LinearLayout.LayoutParams brandParams = new LinearLayout.LayoutParams(brand, brand);
    brandParams.bottomMargin = px(10);
    rail.addView(mascot, brandParams);
    int[] glyphs = {Art.GAMES, Art.APPS, Art.THEME};
    int[] labels = {R.string.games, R.string.apps, R.string.theme};
    int spread = px(10), bar = px(sizes.compact ? 24 : 28);
    for (int i = 0; i < 3; i++) {
      final int target = i;
      FrameLayout slot = new FrameLayout(this);
      LinearLayout.LayoutParams slotParams = new LinearLayout.LayoutParams(-1, px(sizes.railItem));
      slotParams.topMargin = px(10);
      rail.addView(slot, slotParams);
      // The glowing mark of the open tab, against the screen's left edge.
      View mark = new View(this);
      LayerDrawable markArt = new LayerDrawable(new Drawable[] {
          new Art.Halo(look.accent, 0.55f, spread, 0, true), new Art.Shape(look.accent, 0, true)});
      markArt.setLayerInset(1, spread, spread, spread, spread);
      mark.setBackground(markArt);
      FrameLayout.LayoutParams markParams = new FrameLayout.LayoutParams(px(3) + 2 * spread,
          bar + 2 * spread, Gravity.START | Gravity.CENTER_VERTICAL);
      markParams.leftMargin = -spread;
      slot.addView(mark, markParams);
      railMarks[i] = mark;
      Views.Panel button = new Views.Panel(this, px(10), look.angular);
      button.focusRing(look.accentText(), px(2));
      button.setForeground(ripple(px(10)));
      button.setClickable(true);
      button.setContentDescription(localized.getString(labels[i]));
      button.setOnClickListener(v -> showTab(target, true));
      Art.Glyph glyph = new Art.Glyph(glyphs[i], Look.IDLE, px(24));
      ImageView icon = new ImageView(this);
      icon.setImageDrawable(glyph);
      int iconSize = px(sizes.compact ? 22 : 24);
      button.addView(icon, new FrameLayout.LayoutParams(iconSize, iconSize, Gravity.CENTER));
      slot.addView(button, new FrameLayout.LayoutParams(px(sizes.railItem), px(sizes.railItem),
          Gravity.CENTER));
      railButtons[i] = button;
      railGlyphs[i] = glyph;
    }
    return rail;
  }

  private View header(String query) {
    LinearLayout header = new LinearLayout(this);
    header.setOrientation(sizes.stacked ? LinearLayout.VERTICAL : LinearLayout.HORIZONTAL);
    header.setGravity(sizes.stacked ? Gravity.NO_GRAVITY : Gravity.CENTER_VERTICAL);
    LinearLayout titles = new LinearLayout(this);
    titles.setOrientation(LinearLayout.VERTICAL);
    kicker = kicker("");
    titles.addView(kicker, -2, -2);
    heading = text("", sizes.heading, Look.TEXT, Look.Fonts.display(this));
    heading.setLetterSpacing(0.01f);
    heading.setSingleLine(true);
    heading.setEllipsize(TextUtils.TruncateAt.END);
    titles.addView(heading, -2, -2);
    header.addView(titles, sizes.stacked ? new LinearLayout.LayoutParams(-1, -2)
                                         : new LinearLayout.LayoutParams(0, -2, 1));
    Views.Panel box = new Views.Panel(this, px(10), look.angular);
    box.setBackground(glass(px(10)));
    LinearLayout field = new LinearLayout(this);
    field.setGravity(Gravity.CENTER_VERTICAL);
    field.setPadding(px(14), 0, px(10), 0);
    box.addView(field, -1, -1);
    ImageView lens = new ImageView(this);
    lens.setImageDrawable(new Art.Glyph(Art.SEARCH, Look.MUTED, px(18)));
    lens.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
    field.addView(lens, px(18), px(18));
    search = new EditText(this);
    search.setBackground(null);
    search.setTextSize(TypedValue.COMPLEX_UNIT_SP, 15);
    search.setTypeface(Look.Fonts.body(this));
    search.setTextColor(Look.TEXT);
    search.setHintTextColor(Look.MUTED);
    search.setSingleLine();
    search.setEllipsize(TextUtils.TruncateAt.END);
    search.setPadding(px(10), 0, 0, 0);
    search.setImeOptions(EditorInfo.IME_ACTION_SEARCH | EditorInfo.IME_FLAG_NO_EXTRACT_UI);
    search.setText(query);
    search.setOnEditorActionListener((v, action, event) -> {
      InputMethodManager input = getSystemService(InputMethodManager.class);
      if (input != null)
        input.hideSoftInputFromWindow(v.getWindowToken(), 0);
      return true;
    });
    search.addTextChangedListener(new TextWatcher() {
      public void beforeTextChanged(CharSequence s, int start, int count, int after) {}
      public void onTextChanged(CharSequence s, int start, int before, int count) {
        render();
      }
      public void afterTextChanged(Editable e) {}
    });
    field.addView(search, new LinearLayout.LayoutParams(0, -1, 1));
    LinearLayout.LayoutParams boxParams;
    if (sizes.stacked) {
      boxParams = new LinearLayout.LayoutParams(-1, px(sizes.search));
      boxParams.topMargin = px(10);
    } else {
      boxParams = new LinearLayout.LayoutParams(px(300), px(sizes.search));
      boxParams.leftMargin = px(14);
    }
    header.addView(box, boxParams);
    searchBox = box;
    return header;
  }

  private void showTab(int value, boolean byUser) {
    tab = value;
    for (int i = 0; i < 3; i++) {
      boolean selected = i == tab;
      railButtons[i].setBackground(selected ? new Art.Shape(0x14ffffff, px(10), look.angular) : null);
      railButtons[i].setSelected(selected);
      railGlyphs[i].setColor(selected ? look.accent : Look.IDLE);
      railMarks[i].setVisibility(selected ? View.VISIBLE : View.INVISIBLE);
    }
    searchBox.setVisibility(tab == THEME ? View.GONE : View.VISIBLE);
    search.setHint(localized.getString(tab == APPS ? R.string.search_apps : R.string.search_games));
    heading.setText(localized.getString(
        tab == GAMES ? R.string.heading_games : tab == APPS ? R.string.apps : R.string.heading_theme));
    if (byUser && search.length() > 0) {
      search.setText(""); // Renders through the watcher.
    } else {
      render();
    }
    if (byUser)
      search.clearFocus();
    scroller.scrollTo(0, 0);
  }

  private void reload() {
    if (!visible)
      return;
    final int request = ++generation;
    if (pending != null)
      pending.cancel(true);
    pending = worker.submit(() -> {
      List<Entry> items = new ArrayList<>();
      PackageManager pm = getPackageManager();
      Intent query = new Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER);
      Set<ComponentName> seen = new HashSet<>();
      for (ResolveInfo r : pm.queryIntentActivities(query, 0)) {
        if (Thread.currentThread().isInterrupted())
          return;
        ActivityInfo activity = r.activityInfo;
        ComponentName component = new ComponentName(activity.packageName, activity.name);
        if (activity.packageName.equals(getPackageName()) || !seen.add(component))
          continue;
        try {
          ApplicationInfo app = activity.applicationInfo;
          boolean game = app.category == ApplicationInfo.CATEGORY_GAME
              || (app.flags & ApplicationInfo.FLAG_IS_GAME) != 0;
          Drawable art = activity.loadBanner(pm);
          boolean banner = art != null;
          Drawable icon = r.loadIcon(pm);
          if (!banner)
            art = icon;
          int fallback = TINTS[Math.floorMod(component.hashCode(), TINTS.length)];
          items.add(new Entry(component, r.loadLabel(pm).toString(), game, art, banner,
              tint(icon, fallback)));
        } catch (RuntimeException ignored) { /* Package replaced during enumeration. */
        }
      }
      items.sort((a, b) -> a.name.compareToIgnoreCase(b.name));
      runOnUiThread(() -> {
        if (!visible || generation != request)
          return;
        entries.clear();
        entries.addAll(items);
        enumerated = true;
        render();
      });
    });
  }

  /** The icon's own colour, kept bright enough for a cover, or `fallback`. */
  private static int tint(Drawable icon, int fallback) {
    try {
      Drawable.ConstantState state = icon.getConstantState();
      if (state == null)
        return fallback;
      Drawable copy = state.newDrawable().mutate();
      Bitmap bitmap = Bitmap.createBitmap(16, 16, Bitmap.Config.ARGB_8888);
      copy.setBounds(0, 0, 16, 16);
      copy.draw(new Canvas(bitmap));
      long r = 0, g = 0, b = 0, weight = 0;
      for (int y = 0; y < 16; y++) {
        for (int x = 0; x < 16; x++) {
          int c = bitmap.getPixel(x, y);
          if ((c >>> 24) < 200)
            continue;
          int red = (c >> 16) & 0xff, green = (c >> 8) & 0xff, blue = c & 0xff;
          int w = Math.max(red, Math.max(green, blue)) - Math.min(red, Math.min(green, blue)) + 8;
          r += (long) red * w;
          g += (long) green * w;
          b += (long) blue * w;
          weight += w;
        }
      }
      bitmap.recycle();
      if (weight == 0)
        return fallback;
      float[] hsv = new float[3];
      Color.colorToHSV(Color.rgb((int) (r / weight), (int) (g / weight), (int) (b / weight)), hsv);
      hsv[1] = Math.max(0.3f, Math.min(0.85f, hsv[1]));
      hsv[2] = Math.max(0.5f, Math.min(0.85f, hsv[2]));
      return Color.HSVToColor(hsv);
    } catch (RuntimeException failed) {
      return fallback;
    }
  }

  private boolean inGames(Entry e) {
    return getSharedPreferences("categories", 0).getBoolean(e.component.flattenToString(), e.game);
  }

  private int count(Entry e) {
    return plays.getInt(e.component.flattenToString() + "|n", 0);
  }

  private long last(Entry e) {
    return plays.getLong(e.component.flattenToString() + "|t", 0);
  }

  /** Shows the current tab: the theme panel, or the library filtered by the search. */
  private void render() {
    if (content == null || localized == null)
      return;
    content.removeAllViews();
    shown.clear();
    if (tab == THEME) {
      kicker.setText(localized.getString(R.string.kicker_theme));
      content.addView(themePanel(), -1, -2);
      updateEmptyState();
      return;
    }
    boolean games = tab == GAMES;
    String term = search.getText().toString().trim().toLowerCase(Locale.ROOT);
    List<Entry> all = new ArrayList<>();
    for (Entry e : entries)
      if (inGames(e) == games)
        all.add(e);
    if (games) {
      // Opened most often from Home first, then most recently, then by name.
      Map<Entry, Integer> counts = new HashMap<>();
      Map<Entry, Long> lasts = new HashMap<>();
      for (Entry e : all) {
        counts.put(e, count(e));
        lasts.put(e, last(e));
      }
      Collections.sort(all, (a, b) -> {
        int byCount = Integer.compare(counts.get(b), counts.get(a));
        return byCount != 0 ? byCount : Long.compare(lasts.get(b), lasts.get(a));
      });
    }
    for (Entry e : all)
      if (e.name.toLowerCase(Locale.ROOT).contains(term)
          || e.component.getPackageName().toLowerCase(Locale.ROOT).contains(term))
        shown.add(e);
    kicker.setText(!enumerated || all.isEmpty() ? ""
        : localized.getQuantityString(games ? R.plurals.games_installed : R.plurals.apps_count,
            all.size(), all.size()));
    Entry hero = null;
    if (games && term.isEmpty() && !all.isEmpty()) {
      hero = all.get(0);
      for (Entry e : all)
        if (last(e) > last(hero))
          hero = e;
      // At least the design's height; taller when the text needs it (large fonts, short screens).
      View panel = hero(hero, last(hero) > 0);
      panel.setMinimumHeight(px(sizes.hero));
      LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(-1, -2);
      params.bottomMargin = px(sizes.gap);
      content.addView(panel, params);
    }
    Views.Grid grid = games ? new Views.Grid(this, px(sizes.gameColumn), px(14), px(14))
                            : new Views.Grid(this, px(sizes.appColumn), px(12), px(18));
    for (Entry e : shown)
      grid.addView(games ? gameCard(e, e == hero) : appTile(e));
    content.addView(grid, -1, -2);
    updateEmptyState();
  }

  private void updateEmptyState() {
    if (empty == null || localized == null)
      return;
    boolean vacant = tab != THEME && enumerated && shown.isEmpty();
    int message = TextUtils.getTrimmedLength(search.getText()) == 0
        ? (tab == GAMES ? R.string.no_games : R.string.no_apps) : R.string.no_results;
    empty.present(vacant ? localized.getString(message) : "", vacant && resumed && hasWindowFocus());
  }

  private String played(Entry e) {
    long last = last(e);
    if (last <= 0)
      return localized.getString(R.string.never_played);
    long days = Math.max(0, Math.round((startOfDay(System.currentTimeMillis()) - startOfDay(last))
        / (24.0 * 60 * 60 * 1000)));
    if (days == 0)
      return localized.getString(R.string.played_today);
    if (days == 1)
      return localized.getString(R.string.played_yesterday);
    int n = (int) Math.min(days, Integer.MAX_VALUE);
    return localized.getQuantityString(R.plurals.played_days, n, n);
  }

  private static long startOfDay(long time) {
    Calendar day = Calendar.getInstance();
    day.setTimeInMillis(time);
    day.set(Calendar.HOUR_OF_DAY, 0);
    day.set(Calendar.MINUTE, 0);
    day.set(Calendar.SECOND, 0);
    day.set(Calendar.MILLISECOND, 0);
    return day.getTimeInMillis();
  }

  /** The Continue playing panel: the game last opened from Home, or the first one. */
  private View hero(Entry e, boolean played) {
    Views.Panel hero = new Views.Panel(this, px(22), look.angular);
    hero.setBackground(glass(px(22)));
    View glow = new View(this);
    glow.setBackground(new Art.HeroGlow(look.accent, getResources().getDisplayMetrics().density));
    hero.addView(glow, -1, -1);
    int art = px(sizes.heroArt);
    if (e.banner) {
      ImageView banner = image(e.art, ImageView.ScaleType.CENTER_CROP);
      banner.setAlpha(0.9f);
      hero.addView(banner, -1, -1);
      View scrim = new View(this);
      scrim.setBackground(new GradientDrawable(GradientDrawable.Orientation.LEFT_RIGHT,
          new int[] {0xf00b0d11, 0xb00b0d11, 0x200b0d11}));
      hero.addView(scrim, -1, -1);
    } else {
      if (Build.VERSION.SDK_INT >= 31) {
        // A blurred copy of the icon lights the panel behind it.
        ImageView blur = image(e.art, ImageView.ScaleType.FIT_CENTER);
        blur.setRenderEffect(RenderEffect.createBlurEffect(px(26), px(26), Shader.TileMode.DECAL));
        blur.setAlpha(0.65f);
        int size = Math.round(art * 1.3f);
        FrameLayout.LayoutParams params = new FrameLayout.LayoutParams(size, size,
            Gravity.END | Gravity.CENTER_VERTICAL);
        params.rightMargin = px(sizes.heroH) - (size - art) / 2;
        hero.addView(blur, params);
      }
      ImageView icon = image(e.art, ImageView.ScaleType.FIT_CENTER);
      FrameLayout.LayoutParams params = new FrameLayout.LayoutParams(art, art,
          Gravity.END | Gravity.CENTER_VERTICAL);
      params.rightMargin = px(sizes.heroH);
      hero.addView(icon, params);
    }
    LinearLayout text = new LinearLayout(this);
    text.setOrientation(LinearLayout.VERTICAL);
    text.setGravity(Gravity.BOTTOM);
    text.setClipToPadding(false); // The button's light reaches into the padding.
    text.setClipChildren(false);
    text.setPadding(px(sizes.heroH), px(sizes.heroV), px(sizes.heroH), px(sizes.heroV));
    FrameLayout.LayoutParams textParams = new FrameLayout.LayoutParams(-1, -2, Gravity.BOTTOM);
    if (!e.banner)
      textParams.rightMargin = art + px(sizes.heroH) / 2;
    hero.addView(text, textParams);
    text.addView(kicker(localized.getString(played ? R.string.continue_playing : R.string.start_playing)));
    float nameSize = e.name.length() > 22 ? sizes.heroName * 0.75f : sizes.heroName;
    TextView name = text(e.name, nameSize, Look.TEXT, Look.Fonts.display(this));
    name.setMaxLines(2);
    name.setEllipsize(TextUtils.TruncateAt.END);
    name.setIncludeFontPadding(false);
    name.setLetterSpacing(-0.01f);
    name.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
    text.addView(name, spaced(-2, 8));
    TextView meta = text(played(e), 14, Look.SOFT, Look.Fonts.body(this));
    meta.setSingleLine(true);
    meta.setEllipsize(TextUtils.TruncateAt.END);
    text.addView(meta, spaced(-2, 8));
    // The button and its light, which reaches past the button's edges.
    int spread = px(12);
    FrameLayout halo = new FrameLayout(this);
    halo.setBackground(new Art.Halo(look.accent, 0.4f, spread, px(10), look.angular));
    halo.setPadding(spread, spread, spread, spread);
    LinearLayout play = new LinearLayout(this);
    play.setGravity(Gravity.CENTER);
    play.setPadding(px(sizes.compact ? 20 : 28), 0, px(sizes.compact ? 20 : 28), 0);
    play.setBackground(new Art.Shape(look.accent, px(10), look.angular));
    play.setForeground(ripple(px(10)));
    play.setFocusable(true);
    play.setClickable(true);
    play.setContentDescription(localized.getString(R.string.play_game, e.name));
    play.setOnClickListener(v -> launch(e));
    ImageView triangle = new ImageView(this);
    triangle.setImageDrawable(new Art.Glyph(Art.PLAY, Look.INK, px(16)));
    play.addView(triangle, px(16), px(16));
    TextView label = text(localized.getString(R.string.play), 17, Look.INK, Look.Fonts.display(this));
    label.setLetterSpacing(0.08f);
    LinearLayout.LayoutParams labelParams = new LinearLayout.LayoutParams(-2, -2);
    labelParams.leftMargin = px(10);
    play.addView(label, labelParams);
    halo.addView(play, new FrameLayout.LayoutParams(-2, px(sizes.button)));
    LinearLayout.LayoutParams haloParams = new LinearLayout.LayoutParams(-2, -2);
    haloParams.setMargins(-spread, px(sizes.compact ? 8 : 12) - spread, -spread, -spread);
    text.addView(halo, haloParams);
    return hero;
  }

  private View gameCard(Entry e, boolean continued) {
    float cut = px(14);
    Views.Panel card = new Views.Panel(this, cut, look.angular);
    card.setBackground(glass(cut));
    card.setForeground(ripple(cut));
    card.focusRing(look.accentText(), px(2));
    if (continued)
      card.mark(look.accent, px(1.5f));
    card.setClickable(true);
    card.setContentDescription(e.name);
    card.setOnClickListener(v -> launch(e));
    card.setOnLongClickListener(v -> menu(e));
    LinearLayout column = new LinearLayout(this);
    column.setOrientation(LinearLayout.VERTICAL);
    card.addView(column, -1, -2);
    Views.Panel cover = new Views.Panel(this, 0, true);
    cover.ratio(0.54f);
    cover.setBackground(new Art.Shape(0, 0, true).radial(e.tint, Look.mix(e.tint, Look.BG, 0.8f)));
    if (e.banner) {
      cover.addView(image(e.art, ImageView.ScaleType.CENTER_CROP), -1, -1);
    } else {
      int size = px(sizes.compact ? 52 : 64);
      cover.addView(image(e.art, ImageView.ScaleType.FIT_CENTER),
          new FrameLayout.LayoutParams(size, size, Gravity.CENTER));
    }
    column.addView(cover, -1, -2);
    LinearLayout info = new LinearLayout(this);
    info.setOrientation(LinearLayout.VERTICAL);
    info.setPadding(px(12), px(10), px(12), px(12));
    TextView name = text(e.name, 14, Look.TEXT, Look.Fonts.strong(this));
    name.setSingleLine(true);
    name.setEllipsize(TextUtils.TruncateAt.END);
    info.addView(name, -1, -2);
    TextView meta = text(played(e), 12, Look.MUTED, Look.Fonts.body(this));
    meta.setSingleLine(true);
    meta.setEllipsize(TextUtils.TruncateAt.END);
    info.addView(meta, spaced(-1, 3));
    column.addView(info, -1, -2);
    return card;
  }

  private View appTile(Entry e) {
    LinearLayout item = new LinearLayout(this);
    item.setOrientation(LinearLayout.VERTICAL);
    item.setGravity(Gravity.CENTER_HORIZONTAL);
    item.setPadding(px(4), px(10), px(4), px(10));
    item.setFocusable(true);
    item.setClickable(true);
    item.setContentDescription(e.name);
    item.setForeground(ripple(px(12)));
    item.setOnClickListener(v -> launch(e));
    item.setOnLongClickListener(v -> menu(e));
    float cut = px(12);
    Views.Panel tile = new Views.Panel(this, cut, look.angular);
    tile.setBackground(new Art.Shape(0, cut, look.angular)
                           .radial(Look.mix(e.tint, Look.BG, 0.35f), Look.mix(e.tint, Look.BG, 0.8f))
                           .stroke(Look.LINE, px(1)));
    ImageView icon = image(e.art, ImageView.ScaleType.FIT_CENTER);
    int inset = px(sizes.compact ? 8 : 9);
    icon.setPadding(inset, inset, inset, inset);
    tile.addView(icon, -1, -1);
    item.setOnFocusChangeListener((v, focused) -> tile.mark(focused ? look.accentText() : 0, px(2)));
    item.addView(tile, px(sizes.icon), px(sizes.icon));
    TextView name = text(e.name, 13, 0xffc3ccd8, Look.Fonts.body(this));
    name.setGravity(Gravity.CENTER_HORIZONTAL);
    name.setMaxLines(2);
    name.setEllipsize(TextUtils.TruncateAt.END);
    name.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
    item.addView(name, spaced(-1, 8));
    return item;
  }

  private View themePanel() {
    float cut = px(18);
    Views.Panel panel = new Views.Panel(this, cut, look.angular);
    panel.setBackground(glass(cut));
    panel.limit(px(640));
    LinearLayout column = new LinearLayout(this);
    column.setOrientation(LinearLayout.VERTICAL);
    int padH = px(sizes.compact ? 18 : 28), padV = px(sizes.compact ? 18 : 26);
    column.setPadding(padH, padV, padH, padV);
    panel.addView(column, -1, -2);
    column.addView(kicker(localized.getString(R.string.theme_kicker)));
    TextView note = text(localized.getString(R.string.theme_note), 15, Look.SOFT, Look.Fonts.body(this));
    column.addView(note, spaced(-1, 12));
    Views.Wrap swatches = new Views.Wrap(this, px(8), px(8));
    String[] names = localized.getStringArray(R.array.accents);
    for (int i = 0; i < Look.ACCENTS.length; i++) {
      final String accent = Look.ACCENTS[i];
      boolean selected = accent.equals(look.accentName);
      FrameLayout cell = new FrameLayout(this);
      Drawable ring = new Art.Shape(0, px(12), look.angular).stroke(0xffffffff, px(2));
      cell.setBackground(selected ? ring : null);
      cell.setFocusable(true);
      cell.setClickable(true);
      cell.setSelected(selected);
      cell.setContentDescription(names[i]);
      cell.setOnFocusChangeListener((v, focused) -> v.setBackground(focused || v.isSelected() ? ring : null));
      cell.setOnClickListener(v -> choose(Look.ACCENT, accent));
      View swatch = new View(this);
      swatch.setBackground(new Art.Shape(Look.COLORS[i], px(10), look.angular));
      cell.addView(swatch, new FrameLayout.LayoutParams(px(52), px(52), Gravity.CENTER));
      swatches.addView(cell, new ViewGroup.LayoutParams(px(64), px(64)));
    }
    column.addView(swatches, spaced(-1, 14));
    Views.Wrap corners = new Views.Wrap(this, px(8), px(8));
    String[][] shapes = {{Look.ANGULAR, localized.getString(R.string.corners_angular)},
        {Look.ROUNDED, localized.getString(R.string.corners_rounded)}};
    for (String[] shape : shapes) {
      boolean selected = shape[0].equals(look.cornersName());
      TextView option = text(shape[1], 14, selected ? Look.INK : Look.SOFT,
          selected ? Look.Fonts.strong(this) : Look.Fonts.body(this));
      option.setGravity(Gravity.CENTER);
      option.setPadding(px(16), 0, px(16), 0);
      option.setBackground(selected ? new Art.Shape(look.accent, px(8), look.angular)
                                    : new Art.Shape(0x0affffff, px(8), look.angular).stroke(0x1affffff, px(1)));
      option.setForeground(ripple(px(8)));
      option.setFocusable(true);
      option.setClickable(true);
      option.setSelected(selected);
      option.setOnClickListener(v -> choose(Look.CORNERS, shape[0]));
      corners.addView(option, new ViewGroup.LayoutParams(-2, px(40)));
    }
    column.addView(corners, spaced(-1, 18));
    return panel;
  }

  /** Saves a look chosen here; the client takes it on its next exchange with Home. */
  private void choose(String key, String value) {
    String current = key.equals(Look.ACCENT) ? look.accentName : look.cornersName();
    if (!value.equals(current))
      homePreferences.edit().putString(key, value).putBoolean(Look.FROM_HOME, true).apply();
  }

  private boolean menu(Entry item) {
    boolean games = tab == GAMES;
    categoryDialog = new AlertDialog.Builder(this)
        .setTitle(item.name)
        .setItems(new String[] {localized.getString(games ? R.string.move_to_apps : R.string.move_to_games)},
            (dialog, which) -> {
              getSharedPreferences("categories", 0)
                  .edit()
                  .putBoolean(item.component.flattenToString(), !games)
                  .apply();
              render();
            })
        .show();
    return true;
  }

  private void launch(Entry item) {
    // In its own task, as a launcher opens apps. Without it the app joins Home's
    // task: Home's next return (single task) destroys it, the app's process stays,
    // and a game whose engine starts once per process draws nothing when opened
    // again. A running app's task is brought back instead of a second copy.
    Intent intent = Intent.makeMainActivity(item.component)
        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_RESET_TASK_IF_NEEDED);
    try {
      startActivity(intent);
    } catch (ActivityNotFoundException | SecurityException ex) {
      Toast.makeText(this, localized.getString(R.string.launch_failed, item.name),
          Toast.LENGTH_SHORT).show();
      reload();
      return;
    }
    String key = item.component.flattenToString();
    plays.edit()
        .putInt(key + "|n", plays.getInt(key + "|n", 0) + 1)
        .putLong(key + "|t", System.currentTimeMillis())
        .apply();
  }

  private LinearLayout.LayoutParams spaced(int width, int top) {
    LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(width, -2);
    params.topMargin = px(top);
    return params;
  }

  private TextView kicker(String value) {
    TextView v = text(value, 12, look.accentText(), Look.Fonts.strong(this));
    v.setLetterSpacing(0.18f);
    v.setSingleLine(true);
    v.setEllipsize(TextUtils.TruncateAt.END);
    return v;
  }

  private TextView text(String value, float size, int color, Typeface face) {
    TextView v = new TextView(this);
    v.setText(value);
    v.setTextSize(TypedValue.COMPLEX_UNIT_SP, size);
    v.setTextColor(color);
    v.setTypeface(face);
    return v;
  }

  private ImageView image(Drawable art, ImageView.ScaleType scale) {
    ImageView v = new ImageView(this);
    Drawable.ConstantState state = art.getConstantState();
    // One drawable per view: the same instance cannot have two sets of bounds.
    v.setImageDrawable(state == null ? art : state.newDrawable(getResources()).mutate());
    v.setScaleType(scale);
    v.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
    return v;
  }

  private Drawable glass(float cut) {
    return new Art.Shape(Look.GLASS, cut, look.angular).stroke(Look.LINE, px(1));
  }

  private Drawable ripple(float cut) {
    return new RippleDrawable(ColorStateList.valueOf(0x29ffffff), null,
        new Art.Shape(0xffffffff, cut, look.angular));
  }

  private int px(float dp) {
    return Math.round(dp * getResources().getDisplayMetrics().density);
  }

  /** The rail: darker glass with a hairline on its right. */
  private static final class RailBackground extends Drawable {
    private final Paint paint = new Paint();
    private final int line;
    RailBackground(int line) {
      this.line = line;
    }
    @Override
    public void draw(Canvas canvas) {
      Rect b = getBounds();
      paint.setColor(0x8c0a0c10);
      canvas.drawRect(b.left, b.top, b.right - line, b.bottom, paint);
      paint.setColor(0x0fffffff);
      canvas.drawRect(b.right - line, b.top, b.right, b.bottom, paint);
    }
    @Override
    public void setAlpha(int alpha) {}
    @Override
    public void setColorFilter(ColorFilter filter) {}
    @Override
    public int getOpacity() {
      return PixelFormat.TRANSLUCENT;
    }
  }
}
