package org.rustemudroid.remote;

import android.app.Activity;
import android.hardware.Camera;
import android.os.Handler;
import android.os.Looper;
import android.util.Log;
import android.view.Surface;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import java.util.List;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * The back camera's preview on a surface; every few frames, the brightness plane goes to the
 * native reader until it finds a pairing code.
 */
@SuppressWarnings("deprecation")
final class Scanner implements SurfaceHolder.Callback, Camera.PreviewCallback {
  interface Found {
    void link(String link);
  }

  private final Activity activity;
  private final Found found;
  private final Runnable failed;
  private final Handler ui = new Handler(Looper.getMainLooper());
  private final ExecutorService reader = Executors.newSingleThreadExecutor();
  private Camera camera;
  private int width, height;
  private volatile boolean busy, done;
  private long lastRead;

  Scanner(Activity activity, SurfaceView preview, Found found, Runnable failed) {
    this.activity = activity;
    this.found = found;
    this.failed = failed;
    preview.getHolder().addCallback(this);
  }

  @Override
  public void surfaceCreated(SurfaceHolder holder) {
    if (done)
      return;
    try {
      int id = backCamera();
      camera = Camera.open(id);
      Camera.Parameters parameters = camera.getParameters();
      Camera.Size size = closest(parameters.getSupportedPreviewSizes(), 1280, 720);
      parameters.setPreviewSize(size.width, size.height);
      List<String> modes = parameters.getSupportedFocusModes();
      if (modes != null && modes.contains(Camera.Parameters.FOCUS_MODE_CONTINUOUS_PICTURE))
        parameters.setFocusMode(Camera.Parameters.FOCUS_MODE_CONTINUOUS_PICTURE);
      camera.setParameters(parameters);
      width = size.width;
      height = size.height;
      camera.setDisplayOrientation(orientation(id));
      camera.setPreviewDisplay(holder);
      camera.setPreviewCallback(this);
      camera.startPreview();
    } catch (Exception e) {
      Log.w(RemoteActivity.TAG, "camera: " + e);
      stop();
      ui.post(failed);
    }
  }

  @Override
  public void surfaceChanged(SurfaceHolder holder, int format, int w, int h) {}

  @Override
  public void surfaceDestroyed(SurfaceHolder holder) {
    stop();
  }

  void stop() {
    done = true;
    if (camera != null) {
      camera.setPreviewCallback(null);
      camera.stopPreview();
      camera.release();
      camera = null;
    }
    reader.shutdownNow();
  }

  @Override
  public void onPreviewFrame(byte[] data, Camera unused) {
    long now = android.os.SystemClock.uptimeMillis();
    if (busy || done || now - lastRead < 150)
      return;
    lastRead = now;
    busy = true;
    final int w = width, h = height;
    // The preview's first width × height bytes are the brightness plane.
    final byte[] luma = java.util.Arrays.copyOf(data, w * h);
    reader.execute(() -> {
      String link = Native.findLink(luma, w, h, w);
      busy = false;
      if (link != null && !done) {
        ui.post(() -> {
          if (done)
            return;
          stop();
          found.link(link);
        });
      }
    });
  }

  private static int backCamera() {
    Camera.CameraInfo info = new Camera.CameraInfo();
    for (int i = 0; i < Camera.getNumberOfCameras(); i++) {
      Camera.getCameraInfo(i, info);
      if (info.facing == Camera.CameraInfo.CAMERA_FACING_BACK)
        return i;
    }
    return 0;
  }

  private static Camera.Size closest(List<Camera.Size> sizes, int width, int height) {
    Camera.Size best = sizes.get(0);
    long target = (long) width * height, bestGap = Long.MAX_VALUE;
    for (Camera.Size size : sizes) {
      long gap = Math.abs((long) size.width * size.height - target);
      if (gap < bestGap) {
        bestGap = gap;
        best = size;
      }
    }
    return best;
  }

  /** The turn that shows the camera's picture upright on the screen as it is held. */
  private int orientation(int id) {
    Camera.CameraInfo info = new Camera.CameraInfo();
    Camera.getCameraInfo(id, info);
    int rotation = activity.getWindowManager().getDefaultDisplay().getRotation();
    int degrees = rotation == Surface.ROTATION_90 ? 90
        : rotation == Surface.ROTATION_180       ? 180
        : rotation == Surface.ROTATION_270       ? 270
                                                 : 0;
    if (info.facing == Camera.CameraInfo.CAMERA_FACING_FRONT)
      return (360 - (info.orientation + degrees) % 360) % 360;
    return (info.orientation - degrees + 360) % 360;
  }
}
