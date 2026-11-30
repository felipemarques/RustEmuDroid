package org.rustemudroid.remote;

import android.Manifest;
import android.app.Activity;
import android.app.AlertDialog;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Intent;
import android.content.pm.ActivityInfo;
import android.content.pm.PackageManager;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.provider.Settings;
import android.text.InputType;
import android.util.DisplayMetrics;
import android.util.Log;
import android.view.Gravity;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowManager;
import android.widget.Button;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import org.json.JSONArray;
import org.json.JSONObject;

/**
 * The app's one screen in three states: the start page (paired computers, scan, paste), the
 * camera reading a pairing code, and the computer's Android filling the screen.
 */
// The window flags and display calls of Android 8 to 10 are still the ones that work there.
@SuppressWarnings("deprecation")
public final class RemoteActivity extends Activity implements SurfaceHolder.Callback {
  static final String TAG = "RustEmuDroidRemote";
  private static final int BG = 0xff111720, PANEL = 0xff202b38, TEXT = 0xffedf2f6,
                           MUTED = 0xffadbdca, ACCENT = 0xffffa274;
  private static final int CAMERA_REQUEST = 1;

  private final Handler ui = new Handler(Looper.getMainLooper());
  private final ExecutorService closer = Executors.newSingleThreadExecutor();
  private FrameLayout root;
  private Scanner scanner;

  // The stream.
  private long handle;
  private FrameLayout stage;
  private SurfaceView picture;
  private TextView message, figures, safety;
  private LinearLayout bar;
  private boolean showFigures, wasConnected;
  private int videoWidth, videoHeight;
  private long lastLog, connectedAt;
  private String hostLabel = "";

  @Override
  protected void onCreate(Bundle state) {
    super.onCreate(state);
    root = new FrameLayout(this);
    root.setBackgroundColor(BG);
    setContentView(root);
    showStart();
    handleLink(getIntent());
  }

  @Override
  protected void onNewIntent(Intent intent) {
    super.onNewIntent(intent);
    setIntent(intent);
    handleLink(intent);
  }

  /** A pairing link opened from the camera app, a browser or another app. */
  private void handleLink(Intent intent) {
    Uri data = intent == null ? null : intent.getData();
    if (data != null && "rustemudroid".equals(data.getScheme())) {
      intent.setData(null);
      tryLink(data.toString());
    }
  }

  @Override
  protected void onStop() {
    super.onStop();
    // Away from the screen, nothing is shown or heard: the session ends and
    // the paired computer is one tap away on the start page.
    if (handle != 0) {
      disconnect();
      showStart();
    }
    if (scanner != null) {
      scanner.stop();
      scanner = null;
      showStart();
    }
  }

  @Override
  protected void onDestroy() {
    super.onDestroy();
    if (handle != 0)
      disconnect();
    closer.shutdown();
  }

  private int dp(float value) {
    return Math.round(value * getResources().getDisplayMetrics().density);
  }

  private String directory() {
    return getFilesDir().getAbsolutePath();
  }

  private String deviceName() {
    String name = Settings.Global.getString(getContentResolver(), "device_name");
    if (name == null || name.trim().isEmpty())
      name = Build.MODEL;
    return name == null ? "Android" : name;
  }

  private TextView text(String value, float size, int color) {
    TextView view = new TextView(this);
    view.setText(value);
    view.setTextSize(size);
    view.setTextColor(color);
    view.setLineSpacing(0, 1.15f);
    return view;
  }

  private Button button(String label, boolean primary) {
    Button button = new Button(this);
    button.setText(label);
    button.setAllCaps(false);
    button.setTextSize(16);
    button.setTextColor(primary ? 0xff111720 : TEXT);
    GradientDrawable shape = new GradientDrawable();
    shape.setColor(primary ? ACCENT : PANEL);
    shape.setCornerRadius(dp(10));
    button.setBackground(shape);
    button.setPadding(dp(16), dp(12), dp(16), dp(12));
    return button;
  }

  private static LinearLayout.LayoutParams spaced(int top) {
    LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(
        ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
    params.topMargin = top;
    return params;
  }

  private void normalWindow() {
    getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
    getWindow().getDecorView().setSystemUiVisibility(View.SYSTEM_UI_FLAG_VISIBLE);
    setRequestedOrientation(ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED);
  }

  // The start page.

  private void showStart() {
    normalWindow();
    root.removeAllViews();
    ScrollView scroll = new ScrollView(this);
    LinearLayout page = new LinearLayout(this);
    page.setOrientation(LinearLayout.VERTICAL);
    page.setPadding(dp(24), dp(32), dp(24), dp(32));
    scroll.addView(page);

    LinearLayout header = new LinearLayout(this);
    header.setGravity(Gravity.CENTER_VERTICAL);
    ImageView brand = new ImageView(this);
    brand.setImageResource(R.drawable.brand);
    header.addView(brand, new LinearLayout.LayoutParams(dp(48), dp(48)));
    TextView title = text(getString(R.string.app_name), 24, TEXT);
    title.setTypeface(Typeface.DEFAULT_BOLD);
    title.setPadding(dp(12), 0, 0, 0);
    header.addView(title);
    page.addView(header);

    page.addView(text(getString(R.string.intro), 16, TEXT), spaced(dp(20)));
    page.addView(text(getString(R.string.how), 14, MUTED), spaced(dp(10)));

    Button scan = button(getString(R.string.scan), true);
    scan.setOnClickListener(v -> startScan());
    page.addView(scan, spaced(dp(20)));
    Button paste = button(getString(R.string.paste), false);
    paste.setOnClickListener(v -> askLink());
    page.addView(paste, spaced(dp(10)));

    TextView saved = text(getString(R.string.saved), 18, TEXT);
    saved.setTypeface(Typeface.DEFAULT_BOLD);
    page.addView(saved, spaced(dp(28)));
    JSONArray hosts;
    try {
      hosts = new JSONArray(Native.hosts(directory()));
    } catch (Exception e) {
      hosts = new JSONArray();
    }
    if (hosts.length() == 0)
      page.addView(text(getString(R.string.none_saved), 14, MUTED), spaced(dp(8)));
    for (int i = 0; i < hosts.length(); i++) {
      JSONObject host = hosts.optJSONObject(i);
      if (host == null)
        continue;
      final String name = host.optString("name"), address = host.optString("address"),
                   fingerprint = host.optString("fingerprint");
      Button entry = button(name + "\n" + address, false);
      entry.setGravity(Gravity.START | Gravity.CENTER_VERTICAL);
      entry.setOnClickListener(v -> connect(null, address, fingerprint, name));
      entry.setOnLongClickListener(v -> {
        new AlertDialog.Builder(this)
            .setTitle(R.string.forget_title)
            .setMessage(name + "\n\n" + getString(R.string.forget_text))
            .setPositiveButton(R.string.forget, (d, w) -> {
              Native.forget(directory(), fingerprint);
              showStart();
            })
            .setNegativeButton(R.string.cancel, null)
            .show();
        return true;
      });
      page.addView(entry, spaced(dp(8)));
    }
    page.addView(text(getString(R.string.network_note), 13, MUTED), spaced(dp(28)));
    root.addView(scroll);
  }

  private void askLink() {
    final EditText field = new EditText(this);
    field.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI);
    field.setHint("rustemudroid://pair?…");
    ClipboardManager clipboard = (ClipboardManager) getSystemService(CLIPBOARD_SERVICE);
    ClipData clip = clipboard == null ? null : clipboard.getPrimaryClip();
    if (clip != null && clip.getItemCount() > 0) {
      CharSequence value = clip.getItemAt(0).coerceToText(this);
      if (value != null && value.toString().trim().startsWith("rustemudroid://"))
        field.setText(value.toString().trim());
    }
    FrameLayout box = new FrameLayout(this);
    box.setPadding(dp(20), dp(8), dp(20), 0);
    box.addView(field);
    new AlertDialog.Builder(this)
        .setTitle(R.string.paste_title)
        .setView(box)
        .setPositiveButton(R.string.connect, (d, w) -> tryLink(field.getText().toString()))
        .setNegativeButton(R.string.cancel, null)
        .show();
  }

  private void tryLink(String link) {
    int check = Native.checkLink(link);
    if (check == 0) {
      connect(link.trim(), null, null, null);
      return;
    }
    int problem = check == 3 ? R.string.link_expired
        : check == 2         ? R.string.link_damaged
                             : R.string.link_not;
    alert(getString(problem));
  }

  private void alert(String text) {
    new AlertDialog.Builder(this).setMessage(text).setPositiveButton(R.string.ok, null).show();
  }

  // The camera.

  private void startScan() {
    if (checkSelfPermission(Manifest.permission.CAMERA) != PackageManager.PERMISSION_GRANTED) {
      requestPermissions(new String[] {Manifest.permission.CAMERA}, CAMERA_REQUEST);
      return;
    }
    root.removeAllViews();
    FrameLayout page = new FrameLayout(this);
    page.setBackgroundColor(Color.BLACK);
    SurfaceView preview = new SurfaceView(this);
    page.addView(preview, new FrameLayout.LayoutParams(
        ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
    TextView hint = text(getString(R.string.scan_hint), 16, Color.WHITE);
    hint.setBackgroundColor(0xaa000000);
    hint.setGravity(Gravity.CENTER);
    hint.setPadding(dp(16), dp(16), dp(16), dp(16));
    page.addView(hint, new FrameLayout.LayoutParams(
        ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.TOP));
    Button cancel = button(getString(R.string.cancel), false);
    cancel.setOnClickListener(v -> {
      if (scanner != null)
        scanner.stop();
      scanner = null;
      showStart();
    });
    FrameLayout.LayoutParams bottom = new FrameLayout.LayoutParams(
        ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT,
        Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL);
    bottom.bottomMargin = dp(32);
    page.addView(cancel, bottom);
    root.addView(page);
    scanner = new Scanner(this, preview, link -> {
      scanner = null;
      showStart();
      tryLink(link);
    }, () -> {
      scanner = null;
      showStart();
      alert(getString(R.string.camera_failed));
    });
  }

  @Override
  public void onRequestPermissionsResult(int request, String[] permissions, int[] results) {
    if (request != CAMERA_REQUEST)
      return;
    if (results.length > 0 && results[0] == PackageManager.PERMISSION_GRANTED)
      startScan();
    else
      alert(getString(R.string.camera_denied));
  }

  // The stream.

  private void connect(String link, String address, String fingerprint, String name) {
    DisplayMetrics metrics = new DisplayMetrics();
    getWindowManager().getDefaultDisplay().getRealMetrics(metrics);
    int shortSide = Math.min(metrics.widthPixels, metrics.heightPixels);
    int maxHeight = Math.max(360, Math.min(1080, shortSide));
    handle = Native.connect(directory(), deviceName(), link, address, fingerprint, maxHeight, 60);
    if (handle == 0) {
      alert(getString(R.string.link_damaged));
      return;
    }
    hostLabel = name == null ? "" : name;
    wasConnected = false;
    videoWidth = videoHeight = 0;
    showStage();
    ui.post(poll);
  }

  private void showStage() {
    root.removeAllViews();
    getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
    immersive();
    stage = new FrameLayout(this);
    stage.setBackgroundColor(Color.BLACK);
    picture = new SurfaceView(this);
    picture.getHolder().addCallback(this);
    picture.setOnTouchListener((v, event) -> {
      sendTouch(event, v.getWidth(), v.getHeight());
      return true;
    });
    stage.addView(picture, new FrameLayout.LayoutParams(
        ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT, Gravity.CENTER));
    stage.addOnLayoutChangeListener((v, l, t, r, b, ol, ot, or, ob) -> {
      if (r - l != or - ol || b - t != ob - ot)
        ui.post(this::fitPicture);
    });

    message = text(hostLabel.isEmpty() ? getString(R.string.connecting_plain)
                                       : getString(R.string.connecting, hostLabel),
        16, Color.WHITE);
    message.setGravity(Gravity.CENTER);
    message.setPadding(dp(24), dp(24), dp(24), dp(24));
    stage.addView(message, new FrameLayout.LayoutParams(
        ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.CENTER));

    safety = text("", 14, Color.WHITE);
    safety.setBackgroundColor(0xcc111720);
    safety.setPadding(dp(14), dp(10), dp(14), dp(10));
    safety.setVisibility(View.GONE);
    FrameLayout.LayoutParams top = new FrameLayout.LayoutParams(
        ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT,
        Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL);
    top.bottomMargin = dp(16);
    stage.addView(safety, top);

    figures = text("", 12, Color.WHITE);
    figures.setBackgroundColor(0x99000000);
    figures.setPadding(dp(8), dp(4), dp(8), dp(4));
    figures.setVisibility(showFigures ? View.VISIBLE : View.GONE);
    stage.addView(figures, new FrameLayout.LayoutParams(
        ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT,
        Gravity.TOP | Gravity.START));

    // A small handle at the top opens Android's buttons and the way out.
    LinearLayout tools = new LinearLayout(this);
    tools.setOrientation(LinearLayout.VERTICAL);
    tools.setGravity(Gravity.CENTER_HORIZONTAL);
    TextView handleView = text("•••", 14, Color.WHITE);
    handleView.setGravity(Gravity.CENTER);
    GradientDrawable pill = new GradientDrawable();
    pill.setColor(0x66000000);
    pill.setCornerRadius(dp(12));
    handleView.setBackground(pill);
    handleView.setPadding(dp(18), dp(2), dp(18), dp(4));
    bar = new LinearLayout(this);
    bar.setVisibility(View.GONE);
    bar.setBackgroundColor(0xcc111720);
    bar.setPadding(dp(6), dp(6), dp(6), dp(6));
    addTool(R.string.back, () -> Native.press(handle, "GoBack"));
    addTool(R.string.home, () -> Native.press(handle, "GoHome"));
    addTool(R.string.recents, () -> Native.press(handle, "AppSwitch"));
    addTool(R.string.figures, () -> {
      showFigures = !showFigures;
      figures.setVisibility(showFigures ? View.VISIBLE : View.GONE);
    });
    addTool(R.string.disconnect, () -> {
      disconnect();
      showStart();
    });
    handleView.setOnClickListener(v -> toggleBar());
    tools.addView(handleView);
    tools.addView(bar);
    stage.addView(tools, new FrameLayout.LayoutParams(
        ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT,
        Gravity.TOP | Gravity.CENTER_HORIZONTAL));
    root.addView(stage);
  }

  private final Runnable hideBar = () -> {
    if (bar != null)
      bar.setVisibility(View.GONE);
  };

  private void toggleBar() {
    boolean open = bar.getVisibility() != View.VISIBLE;
    bar.setVisibility(open ? View.VISIBLE : View.GONE);
    ui.removeCallbacks(hideBar);
    if (open)
      ui.postDelayed(hideBar, 5000);
  }

  private void addTool(int label, Runnable action) {
    Button tool = button(getString(label), false);
    tool.setTextSize(13);
    tool.setPadding(dp(10), dp(6), dp(10), dp(6));
    tool.setOnClickListener(v -> {
      action.run();
      ui.removeCallbacks(hideBar);
      ui.postDelayed(hideBar, 5000);
    });
    LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(
        ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
    params.leftMargin = params.rightMargin = dp(3);
    bar.addView(tool, params);
  }

  private void immersive() {
    getWindow().getDecorView().setSystemUiVisibility(View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
        | View.SYSTEM_UI_FLAG_FULLSCREEN | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
        | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
        | View.SYSTEM_UI_FLAG_LAYOUT_STABLE);
  }

  @Override
  public void onWindowFocusChanged(boolean focused) {
    super.onWindowFocusChanged(focused);
    if (focused && handle != 0)
      immersive();
  }

  /** The picture as large as the screen allows, with its own proportions. */
  private void fitPicture() {
    if (stage == null || picture == null || videoWidth <= 0 || videoHeight <= 0)
      return;
    int width = stage.getWidth(), height = stage.getHeight();
    if (width <= 0 || height <= 0)
      return;
    float scale = Math.min(width / (float) videoWidth, height / (float) videoHeight);
    FrameLayout.LayoutParams params = new FrameLayout.LayoutParams(
        Math.round(videoWidth * scale), Math.round(videoHeight * scale), Gravity.CENTER);
    picture.setLayoutParams(params);
  }

  private void disconnect() {
    final long closing = handle;
    handle = 0;
    ui.removeCallbacks(poll);
    if (picture != null)
      picture.getHolder().removeCallback(this);
    picture = null;
    stage = null;
    if (closing != 0)
      closer.execute(() -> Native.close(closing));
  }

  private final Runnable poll = new Runnable() {
    @Override
    public void run() {
      if (handle == 0)
        return;
      String json = Native.status(handle);
      if (json != null)
        show(json);
      if (handle != 0)
        ui.postDelayed(this, 250);
    }
  };

  private void show(String json) {
    JSONObject status;
    try {
      status = new JSONObject(json);
    } catch (Exception e) {
      return;
    }
    String state = status.optString("state");
    String host = status.optString("host_name");
    if (!host.isEmpty())
      hostLabel = host;
    long now = android.os.SystemClock.uptimeMillis();
    if (now - lastLog >= (showFigures ? 1000 : 10000)) {
      lastLog = now;
      Log.i(TAG, json);
    }
    switch (state) {
      case "connecting":
        message.setVisibility(View.VISIBLE);
        break;
      case "connected": {
        int width = status.optInt("width"), height = status.optInt("height");
        boolean shown = status.optLong("keyframes") > 0 && width > 0 && height > 0;
        if (!wasConnected) {
          wasConnected = true;
          connectedAt = now;
          String number = status.optString("safety_number");
          if (!number.isEmpty()) {
            safety.setText(getString(R.string.safety, number));
            safety.setVisibility(View.VISIBLE);
            ui.postDelayed(() -> {
              if (safety != null)
                safety.setVisibility(View.GONE);
            }, 10000);
          }
        }
        if (!shown) {
          message.setText(R.string.waiting_picture);
          message.setVisibility(View.VISIBLE);
        } else if (!status.optBoolean("can_control") && now - connectedAt < 6000) {
          // Said for a few seconds, then out of the way of the picture.
          message.setText(R.string.watch_only);
          message.setVisibility(View.VISIBLE);
        } else {
          message.setVisibility(View.GONE);
        }
        if (shown && (width != videoWidth || height != videoHeight)) {
          videoWidth = width;
          videoHeight = height;
          setRequestedOrientation(width > height
                  ? ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
                  : ActivityInfo.SCREEN_ORIENTATION_SENSOR_PORTRAIT);
          fitPicture();
        }
        if (showFigures) {
          figures.setText(String.format(java.util.Locale.ROOT,
              "%.0f FPS · %s ms · %d kbps · %dx%d · rtt %s ms", status.optDouble("fps"),
              number(status, "latency_p50_ms"), status.optLong("kbps"), width, height,
              number(status, "rtt_ms")));
        }
        break;
      }
      case "refused":
        end(refusal(status.optString("reason")));
        break;
      case "failed":
        end(getString(R.string.failed, status.optString("error")));
        break;
      case "closed":
        end(getString(R.string.closed));
        break;
      default:
        break;
    }
  }

  private static String number(JSONObject status, String key) {
    return status.isNull(key) ? "–" : String.format(java.util.Locale.ROOT, "%.1f", status.optDouble(key));
  }

  private String refusal(String reason) {
    switch (reason) {
      case "pairing_failed":
        return getString(R.string.refused_pairing_failed);
      case "too_many_attempts":
        return getString(R.string.refused_too_many);
      case "protocol":
        return getString(R.string.refused_protocol);
      case "busy":
        return getString(R.string.refused_busy);
      case "revoked":
        return getString(R.string.refused_revoked);
      default:
        return getString(R.string.refused_not_paired);
    }
  }

  private void end(String text) {
    disconnect();
    showStart();
    alert(text);
  }

  private void sendTouch(MotionEvent event, int width, int height) {
    if (handle == 0 || width <= 0 || height <= 0)
      return;
    int action = event.getActionMasked();
    int count = event.getPointerCount();
    int from = 0, to = count;
    boolean down = true;
    switch (action) {
      case MotionEvent.ACTION_DOWN:
      case MotionEvent.ACTION_POINTER_DOWN:
        from = event.getActionIndex();
        to = from + 1;
        break;
      case MotionEvent.ACTION_UP:
      case MotionEvent.ACTION_POINTER_UP:
        from = event.getActionIndex();
        to = from + 1;
        down = false;
        break;
      case MotionEvent.ACTION_CANCEL:
        down = false;
        break;
      case MotionEvent.ACTION_MOVE:
        break;
      default:
        return;
    }
    int n = to - from;
    int[] ids = new int[n];
    float[] positions = new float[n * 2];
    boolean[] downs = new boolean[n];
    for (int i = 0; i < n; i++) {
      int index = from + i;
      ids[i] = event.getPointerId(index);
      positions[i * 2] = event.getX(index) / width;
      positions[i * 2 + 1] = event.getY(index) / height;
      downs[i] = down;
    }
    Native.touch(handle, ids, positions, downs);
  }

  @Override
  public boolean dispatchKeyEvent(KeyEvent event) {
    if (handle == 0)
      return super.dispatchKeyEvent(event);
    int code = event.getKeyCode();
    // The phone's own volume stays the phone's.
    if (code == KeyEvent.KEYCODE_VOLUME_UP || code == KeyEvent.KEYCODE_VOLUME_DOWN
        || code == KeyEvent.KEYCODE_VOLUME_MUTE)
      return super.dispatchKeyEvent(event);
    if (code == KeyEvent.KEYCODE_BACK) {
      if (event.getAction() == KeyEvent.ACTION_UP && !event.isCanceled())
        Native.press(handle, "GoBack");
      return true;
    }
    if (event.getAction() == KeyEvent.ACTION_MULTIPLE)
      return super.dispatchKeyEvent(event);
    if (event.getRepeatCount() > 0)
      return true;
    if (Native.key(handle, code, event.getAction() == KeyEvent.ACTION_DOWN))
      return true;
    return super.dispatchKeyEvent(event);
  }

  @Override
  public void onBackPressed() {
    if (scanner != null) {
      scanner.stop();
      scanner = null;
      showStart();
      return;
    }
    super.onBackPressed();
  }

  // The picture's surface.

  @Override
  public void surfaceCreated(SurfaceHolder holder) {
    if (handle != 0)
      Native.setSurface(handle, holder.getSurface());
  }

  @Override
  public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {}

  @Override
  public void surfaceDestroyed(SurfaceHolder holder) {
    if (handle != 0)
      Native.setSurface(handle, null);
  }
}
