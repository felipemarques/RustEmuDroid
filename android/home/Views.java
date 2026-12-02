package org.rustemudroid.home;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.Rect;
import android.view.View;
import android.view.ViewGroup;
import android.widget.FrameLayout;

/** Layouts of Home that the platform has no equivalent for. */
final class Views {
  private Views() {}

  /**
   * A panel in the chosen corner style. Its children are clipped to the shape, and a ring in the
   * accent shows focus or the game of the Continue playing panel.
   */
  static class Panel extends FrameLayout {
    private final Path clip = new Path(), ring = new Path();
    private final Paint ringPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final float cut;
    private final boolean angular;
    private int marked, focused, limit;
    private float ratio;

    Panel(Context context, float cut, boolean angular) {
      super(context);
      this.cut = cut;
      this.angular = angular;
      ringPaint.setStyle(Paint.Style.STROKE);
      setWillNotDraw(false);
    }

    /** A ring that stays, as for the game in the Continue playing panel. */
    void mark(int color, float width) {
      marked = color;
      ringPaint.setStrokeWidth(width);
      invalidate();
    }

    /** The ring shown while the panel has focus (keyboard or controller). */
    void focusRing(int color, float width) {
      focused = color;
      ringPaint.setStrokeWidth(width);
      setFocusable(true);
    }

    /** The widest the panel gets. Zero: no limit. */
    void limit(int width) {
      limit = width;
    }

    /** Height as a fraction of the width, for covers. Zero: as measured. */
    void ratio(float ratio) {
      this.ratio = ratio;
    }

    @Override
    protected void onMeasure(int widthSpec, int heightSpec) {
      if (limit > 0 && MeasureSpec.getMode(widthSpec) != MeasureSpec.UNSPECIFIED
          && MeasureSpec.getSize(widthSpec) > limit)
        widthSpec = MeasureSpec.makeMeasureSpec(limit, MeasureSpec.getMode(widthSpec));
      if (ratio > 0 && MeasureSpec.getMode(widthSpec) == MeasureSpec.EXACTLY) {
        int height = Math.round(MeasureSpec.getSize(widthSpec) * ratio);
        heightSpec = MeasureSpec.makeMeasureSpec(height, MeasureSpec.EXACTLY);
      }
      super.onMeasure(widthSpec, heightSpec);
    }

    @Override
    protected void onSizeChanged(int w, int h, int oldw, int oldh) {
      super.onSizeChanged(w, h, oldw, oldh);
      Art.outline(clip, 0, 0, w, h, cut, angular);
      float half = ringPaint.getStrokeWidth() / 2;
      Art.outline(ring, half, half, w - half, h - half, cut - half * (angular ? 0.41f : 1), angular);
    }

    @Override
    protected void onFocusChanged(boolean gained, int direction, Rect previous) {
      super.onFocusChanged(gained, direction, previous);
      invalidate();
    }

    @Override
    protected void dispatchDraw(Canvas canvas) {
      int save = canvas.save();
      canvas.clipPath(clip);
      super.dispatchDraw(canvas);
      canvas.restoreToCount(save);
      int color = isFocused() && focused != 0 ? focused : marked;
      if (color != 0) {
        ringPaint.setColor(color);
        canvas.drawPath(ring, ringPaint);
      }
    }
  }

  /**
   * Children in equal columns at least `minimum` wide; a row is as tall as its tallest child.
   */
  static final class Grid extends ViewGroup {
    private final int minimum, across, down;
    private int columns = 1, column;

    Grid(Context context, int minimum, int across, int down) {
      super(context);
      this.minimum = minimum;
      this.across = across;
      this.down = down;
    }

    @Override
    protected void onMeasure(int widthSpec, int heightSpec) {
      int width = MeasureSpec.getSize(widthSpec) - getPaddingLeft() - getPaddingRight();
      columns = Math.max(1, (width + across) / (minimum + across));
      column = Math.max(0, (width - across * (columns - 1)) / columns);
      int height = 0, row = 0;
      int exact = MeasureSpec.makeMeasureSpec(column, MeasureSpec.EXACTLY);
      int free = MeasureSpec.makeMeasureSpec(0, MeasureSpec.UNSPECIFIED);
      int count = 0;
      for (int i = 0; i < getChildCount(); i++) {
        View child = getChildAt(i);
        if (child.getVisibility() == GONE)
          continue;
        child.measure(exact, free);
        row = Math.max(row, child.getMeasuredHeight());
        if (++count % columns == 0) {
          height += row + down;
          row = 0;
        }
      }
      height += count % columns != 0 ? row : count > 0 ? -down : 0;
      setMeasuredDimension(MeasureSpec.getSize(widthSpec),
          resolveSize(height + getPaddingTop() + getPaddingBottom(), heightSpec));
    }

    @Override
    protected void onLayout(boolean changed, int l, int t, int r, int b) {
      int y = getPaddingTop(), row = 0, count = 0;
      for (int i = 0; i < getChildCount(); i++) {
        View child = getChildAt(i);
        if (child.getVisibility() == GONE)
          continue;
        int x = getPaddingLeft() + (count % columns) * (column + across);
        child.layout(x, y, x + child.getMeasuredWidth(), y + child.getMeasuredHeight());
        row = Math.max(row, child.getMeasuredHeight());
        if (++count % columns == 0) {
          y += row + down;
          row = 0;
        }
      }
    }
  }

  /** Children at their own size, left to right, wrapping onto new lines. */
  static final class Wrap extends ViewGroup {
    private final int across, down;

    Wrap(Context context, int across, int down) {
      super(context);
      this.across = across;
      this.down = down;
    }

    @Override
    protected void onMeasure(int widthSpec, int heightSpec) {
      int width = MeasureSpec.getSize(widthSpec);
      boolean bounded = MeasureSpec.getMode(widthSpec) != MeasureSpec.UNSPECIFIED;
      int x = 0, y = 0, line = 0, widest = 0;
      for (int i = 0; i < getChildCount(); i++) {
        View child = getChildAt(i);
        measureChild(child, MeasureSpec.makeMeasureSpec(width, bounded ? MeasureSpec.AT_MOST
            : MeasureSpec.UNSPECIFIED), heightSpec);
        int w = child.getMeasuredWidth();
        if (x > 0 && bounded && x + w > width) {
          y += line + down;
          x = 0;
          line = 0;
        }
        x += w + across;
        widest = Math.max(widest, x - across);
        line = Math.max(line, child.getMeasuredHeight());
      }
      setMeasuredDimension(bounded ? width : widest, y + line);
    }

    @Override
    protected void onLayout(boolean changed, int l, int t, int r, int b) {
      int width = r - l, x = 0, y = 0, line = 0;
      for (int i = 0; i < getChildCount(); i++) {
        View child = getChildAt(i);
        int w = child.getMeasuredWidth(), h = child.getMeasuredHeight();
        if (x > 0 && x + w > width) {
          y += line + down;
          x = 0;
          line = 0;
        }
        child.layout(x, y, x + w, y + h);
        x += w + across;
        line = Math.max(line, h);
      }
    }
  }
}
