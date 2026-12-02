package org.rustemudroid.home;

import android.graphics.Canvas;
import android.graphics.ColorFilter;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.PixelFormat;
import android.graphics.RadialGradient;
import android.graphics.Rect;
import android.graphics.RectF;
import android.graphics.Shader;
import android.graphics.drawable.Drawable;

/** The drawings of Home: cut or rounded shapes, soft glows and line icons. */
final class Art {
  private Art() {}

  /**
   * The outline of a panel: cut diagonally at the top left and bottom right, or rounded with a
   * radius a little larger than the cut.
   */
  static Path outline(Path path, float left, float top, float right, float bottom, float cut,
      boolean angular) {
    path.reset();
    float room = Math.max(0, Math.min(right - left, bottom - top) / 2);
    if (angular) {
      float c = Math.min(cut, room);
      path.moveTo(left + c, top);
      path.lineTo(right, top);
      path.lineTo(right, bottom - c);
      path.lineTo(right - c, bottom);
      path.lineTo(left, bottom);
      path.lineTo(left, top + c);
      path.close();
    } else {
      float r = Math.min(cut * 1.2f, room);
      path.addRoundRect(left, top, right, bottom, r, r, Path.Direction.CW);
    }
    return path;
  }

  /** A filled shape with an optional border, or a radial gradient like the game covers. */
  static final class Shape extends Drawable {
    private final Paint fill = new Paint(Paint.ANTI_ALIAS_FLAG), line = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Path path = new Path(), border = new Path();
    private final float cut;
    private final boolean angular;
    private float width, outset;
    private int[] radial;

    Shape(int color, float cut, boolean angular) {
      fill.setColor(color);
      this.cut = cut;
      this.angular = angular;
      line.setStyle(Paint.Style.STROKE);
    }

    Shape stroke(int color, float width) {
      line.setColor(color);
      line.setStrokeWidth(width);
      this.width = width;
      return this;
    }

    /** Draws the border outside the bounds' shape by `outset`, as a focus or selection ring. */
    Shape outset(float outset) {
      this.outset = outset;
      return this;
    }

    /** Fills with `inner` at 30 % / 20 % of the box fading to `outer`. */
    Shape radial(int inner, int outer) {
      radial = new int[] {inner, outer, outer};
      fill.setColor(0xff000000); // The paint's alpha scales the gradient.
      return this;
    }

    @Override
    protected void onBoundsChange(Rect b) {
      outline(path, b.left, b.top, b.right, b.bottom, cut, angular);
      float h = width / 2 - outset;
      outline(border, b.left + h, b.top + h, b.right - h, b.bottom - h,
          cut + (angular ? -h * 0.41f : -h), angular);
      if (radial != null && !b.isEmpty()) {
        float x = b.left + b.width() * 0.3f, y = b.top + b.height() * 0.2f;
        float far = (float) Math.hypot(Math.max(x - b.left, b.right - x), Math.max(y - b.top, b.bottom - y));
        fill.setShader(new RadialGradient(x, y, far, radial, new float[] {0, 0.75f, 1},
            Shader.TileMode.CLAMP));
      }
    }

    @Override
    public void draw(Canvas canvas) {
      if (radial != null || (fill.getColor() >>> 24) != 0)
        canvas.drawPath(path, fill);
      if (width > 0)
        canvas.drawPath(border, line);
    }

    @Override
    public void setAlpha(int alpha) {
      fill.setAlpha(alpha);
    }

    @Override
    public void setColorFilter(ColorFilter filter) {
      fill.setColorFilter(filter);
      line.setColorFilter(filter);
    }

    @Override
    public int getOpacity() {
      return PixelFormat.TRANSLUCENT;
    }
  }

  /** A soft light around a shape, drawn as layers that thin out over `spread`. */
  static final class Halo extends Drawable {
    private static final int LAYERS = 9;
    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Path path = new Path();
    private final float spread, cut;
    private final boolean angular;

    Halo(int color, float strength, float spread, float cut, boolean angular) {
      float layer = (float) (1 - Math.pow(1 - strength, 1.0 / LAYERS));
      paint.setColor(Look.alpha(color, layer));
      this.spread = spread;
      this.cut = cut;
      this.angular = angular;
    }

    @Override
    public void draw(Canvas canvas) {
      Rect b = getBounds();
      for (int i = 1; i <= LAYERS; i++) {
        float grow = spread * i / LAYERS;
        float inset = spread - grow;
        outline(path, b.left + inset, b.top + inset, b.right - inset, b.bottom - inset,
            cut + grow * (angular ? 0.41f : 1), angular);
        canvas.drawPath(path, paint);
      }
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

  /** An oval of light in the accent colour that fades to nothing at its edge. */
  static void spot(Canvas canvas, Paint paint, float cx, float cy, float rx, float ry, int color,
      float opacity) {
    if (rx <= 0 || ry <= 0)
      return;
    paint.setShader(new RadialGradient(0, 0, rx,
        new int[] {Look.alpha(color, opacity), Look.alpha(color, opacity * 0.45f), color & 0xffffff},
        new float[] {0, 0.55f, 1}, Shader.TileMode.CLAMP));
    canvas.save();
    canvas.translate(cx, cy);
    canvas.scale(1, ry / rx);
    canvas.drawCircle(0, 0, rx, paint);
    canvas.restore();
  }

  /** The page: near black with two glows in the accent, top left and bottom right. */
  static final class Backdrop extends Drawable {
    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final int accent;

    Backdrop(int accent) {
      this.accent = accent;
    }

    @Override
    public void draw(Canvas canvas) {
      Rect b = getBounds();
      canvas.drawColor(Look.BG);
      float w = b.width(), h = b.height();
      // Proportions of the approved 1280 x 720 design.
      float scale = Math.max(w / 1280f, h / 720f);
      spot(canvas, paint, b.left + 180 * w / 1280f, b.top + 50 * h / 720f, 380 * scale, 310 * scale,
          accent, 0.30f);
      spot(canvas, paint, b.left + 1110 * w / 1280f, b.top + 690 * h / 720f, 410 * scale,
          350 * scale, accent, 0.19f);
    }

    @Override
    public void setAlpha(int alpha) {}

    @Override
    public void setColorFilter(ColorFilter filter) {}

    @Override
    public int getOpacity() {
      return PixelFormat.OPAQUE;
    }
  }

  /** The light at the top right of the Continue playing panel. */
  static final class HeroGlow extends Drawable {
    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final int accent;
    private final float dp;

    HeroGlow(int accent, float dp) {
      this.accent = accent;
      this.dp = dp;
    }

    @Override
    public void draw(Canvas canvas) {
      Rect b = getBounds();
      spot(canvas, paint, b.right - 230 * dp, b.top + 140 * dp, 310 * dp, 260 * dp, accent, 0.52f);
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

  static final int GAMES = 0, APPS = 1, THEME = 2, SEARCH = 3, PLAY = 4;

  /** Line icons on a 24-unit grid. */
  static final class Glyph extends Drawable {
    private final Paint stroke = new Paint(Paint.ANTI_ALIAS_FLAG), solid = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Path path = new Path();
    private final RectF box = new RectF();
    private final int kind, size;

    Glyph(int kind, int color, int size) {
      this.kind = kind;
      this.size = size;
      stroke.setStyle(Paint.Style.STROKE);
      stroke.setStrokeCap(Paint.Cap.ROUND);
      stroke.setStrokeJoin(Paint.Join.ROUND);
      stroke.setColor(color);
      solid.setColor(color);
    }

    void setColor(int color) {
      stroke.setColor(color);
      solid.setColor(color);
      invalidateSelf();
    }

    @Override
    public int getIntrinsicWidth() {
      return size;
    }

    @Override
    public int getIntrinsicHeight() {
      return size;
    }

    @Override
    public void draw(Canvas canvas) {
      Rect b = getBounds();
      float u = Math.min(b.width(), b.height()) / 24f;
      canvas.save();
      canvas.translate(b.exactCenterX() - 12 * u, b.exactCenterY() - 12 * u);
      canvas.scale(u, u);
      stroke.setStrokeWidth(2);
      switch (kind) {
        case GAMES:
          box.set(2, 6.5f, 22, 17.5f);
          canvas.drawRoundRect(box, 5.5f, 5.5f, stroke);
          canvas.drawLine(5.5f, 12, 10.5f, 12, stroke);
          canvas.drawLine(8, 9.5f, 8, 14.5f, stroke);
          canvas.drawCircle(15.5f, 10.5f, 1.3f, solid);
          canvas.drawCircle(18.5f, 13.5f, 1.3f, solid);
          break;
        case APPS:
          for (int i = 0; i < 4; i++) {
            float x = i % 2 == 0 ? 3.5f : 13.5f, y = i < 2 ? 3.5f : 13.5f;
            box.set(x, y, x + 7, y + 7);
            canvas.drawRoundRect(box, 1.5f, 1.5f, stroke);
          }
          break;
        case THEME:
          path.reset();
          path.moveTo(12, 3);
          path.cubicTo(6.5f, 3, 3, 7, 3, 12);
          path.cubicTo(3, 17, 7, 21, 12, 21);
          path.cubicTo(13.4f, 21, 14, 20, 13.4f, 18.8f);
          path.cubicTo(12.7f, 17.3f, 13.6f, 15.5f, 15.4f, 15.5f);
          path.lineTo(17.5f, 15.5f);
          path.cubicTo(19.6f, 15.5f, 21, 14, 21, 11.8f);
          path.cubicTo(21, 6.9f, 17, 3, 12, 3);
          path.close();
          canvas.drawPath(path, stroke);
          canvas.drawCircle(7.6f, 11.5f, 1.4f, solid);
          canvas.drawCircle(10.4f, 7.4f, 1.4f, solid);
          canvas.drawCircle(15.2f, 7.8f, 1.4f, solid);
          break;
        case SEARCH:
          canvas.drawCircle(11, 11, 7, stroke);
          canvas.drawLine(16.5f, 16.5f, 21, 21, stroke);
          break;
        default:
          path.reset();
          path.moveTo(8, 5);
          path.lineTo(8, 19);
          path.lineTo(19, 12);
          path.close();
          canvas.drawPath(path, solid);
      }
      canvas.restore();
    }

    @Override
    public void setAlpha(int alpha) {
      stroke.setAlpha(alpha);
      solid.setAlpha(alpha);
    }

    @Override
    public void setColorFilter(ColorFilter filter) {
      stroke.setColorFilter(filter);
      solid.setColorFilter(filter);
    }

    @Override
    public int getOpacity() {
      return PixelFormat.TRANSLUCENT;
    }
  }
}
