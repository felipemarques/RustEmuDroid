package org.rustemudroid.remote;

import android.view.Surface;

/** The native library: the connection, the decoders and the pairing code reader. */
final class Native {
  static {
    System.loadLibrary("rustemudroid_remote");
  }

  private Native() {}

  /** 0 good, 1 not a pairing link, 2 damaged, 3 expired. */
  static native int checkLink(String link);

  /** A pairing link, or a paired computer's address and certificate when link is null. 0 fails. */
  static native long connect(String directory, String name, String link, String address,
      String fingerprint, int maxHeight, int maxFps);

  static native void setSurface(long handle, Surface surface);

  /** Pointer ids, x and y pairs as fractions of the picture, and whether each is down. */
  static native void touch(long handle, int[] pointers, float[] positions, boolean[] down);

  /** Whether the computer takes this key. */
  static native boolean key(long handle, int code, boolean down);

  /** GoBack, GoHome or AppSwitch. */
  static native void press(long handle, String name);

  /** JSON, or null for a closed connection. */
  static native String status(long handle);

  /** Ends the connection; may wait a moment, so not on the main thread. */
  static native void close(long handle);

  static native String hosts(String directory);

  static native void forget(String directory, String fingerprint);

  static native String findLink(byte[] luma, int width, int height, int stride);
}
