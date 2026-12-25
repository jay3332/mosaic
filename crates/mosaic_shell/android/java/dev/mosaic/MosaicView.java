package dev.mosaic;

import android.content.ClipData;
import android.content.Context;
import android.graphics.Matrix;
import android.net.Uri;
import android.os.Bundle;
import android.os.SystemClock;
import android.view.DragEvent;
import android.view.InputDevice;
import android.view.KeyCharacterMap;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.SurfaceView;
import android.view.View;
import android.view.accessibility.AccessibilityManager;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityNodeProvider;
import android.view.inputmethod.CursorAnchorInfo;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import java.util.ArrayList;
import java.util.List;

/** Fills the window: the surface, and what fingers, pens, mice, keys and input methods do to it. */
final class MosaicView extends SurfaceView {
    private static final int MOVED = 0;
    private static final int PRESSED = 1;
    private static final int RELEASED = 2;
    private static final int LEFT = 3;
    private static final int CANCELLED = 4;

    private final MosaicActivity activity;
    /** A mouse is held down without saying which button. */
    private boolean buttonless;
    /** Fingers move on a touchpad, and the system makes a finger on the screen of that. */
    private boolean swiping;
    /** An accent that waits for its letter. */
    private int accent;

    private boolean hasField;
    private int inputType;
    private int imeOptions;
    /** The input method doesn't want to hear of every step. */
    private int batch;
    private boolean changed;
    /** The input method wants to know where the caret is. */
    private boolean followsCaret;
    private final float[] caret = new float[3];

    MosaicView(MosaicActivity activity) {
        super(activity);
        this.activity = activity;
        setFocusable(true);
        setFocusableInTouchMode(true);
    }

    // Pointers.

    private void send(MotionEvent e, int phase, int index, int history, int button) {
        boolean past = history >= 0;
        activity.pointer(
                phase,
                isMouse(e) ? MotionEvent.TOOL_TYPE_MOUSE : e.getToolType(index),
                e.getPointerId(index),
                past ? e.getHistoricalX(index, history) : e.getX(index),
                past ? e.getHistoricalY(index, history) : e.getY(index),
                past ? e.getHistoricalPressure(index, history) : e.getPressure(index),
                past
                        ? e.getHistoricalAxisValue(MotionEvent.AXIS_TILT, index, history)
                        : e.getAxisValue(MotionEvent.AXIS_TILT, index),
                past ? e.getHistoricalOrientation(index, history) : e.getOrientation(index),
                e.getButtonState(),
                button,
                e.getMetaState(),
                past ? e.getHistoricalEventTime(history) : e.getEventTime());
    }

    private boolean isMouse(MotionEvent e) {
        return e.isFromSource(InputDevice.SOURCE_MOUSE) && !swiping;
    }

    @Override
    public boolean onTouchEvent(MotionEvent e) {
        int action = e.getActionMasked();
        if (action == MotionEvent.ACTION_DOWN) {
            swiping = false;
            buttonless = isMouse(e) && e.getButtonState() == 0;
            swiping = buttonless && e.getToolType(0) == MotionEvent.TOOL_TYPE_FINGER;
            // Otherwise movements wait for the next picture, and the answer to them for the one after.
            requestUnbufferedDispatch(e);
        }
        // A mouse says which button in events of their own.
        boolean direct = !isMouse(e) || buttonless;
        switch (action) {
            case MotionEvent.ACTION_DOWN:
            case MotionEvent.ACTION_POINTER_DOWN:
                if (direct) {
                    send(e, PRESSED, e.getActionIndex(), -1, 0);
                }
                return true;
            case MotionEvent.ACTION_UP:
            case MotionEvent.ACTION_POINTER_UP:
                if (direct) {
                    send(e, RELEASED, e.getActionIndex(), -1, 0);
                }
                return true;
            case MotionEvent.ACTION_CANCEL:
                for (int i = 0; i < e.getPointerCount(); i++) {
                    send(e, CANCELLED, i, -1, 0);
                }
                return true;
            case MotionEvent.ACTION_MOVE:
                for (int h = 0; h < e.getHistorySize(); h++) {
                    for (int i = 0; i < e.getPointerCount(); i++) {
                        send(e, MOVED, i, h, 0);
                    }
                }
                for (int i = 0; i < e.getPointerCount(); i++) {
                    send(e, MOVED, i, -1, 0);
                }
                return true;
            default:
                return super.onTouchEvent(e);
        }
    }

    @Override
    public boolean onGenericMotionEvent(MotionEvent e) {
        if ((e.getSource() & InputDevice.SOURCE_CLASS_POINTER) == 0) {
            return super.onGenericMotionEvent(e);
        }
        switch (e.getActionMasked()) {
            case MotionEvent.ACTION_HOVER_ENTER:
            case MotionEvent.ACTION_HOVER_MOVE:
                send(e, MOVED, 0, -1, 0);
                return true;
            case MotionEvent.ACTION_HOVER_EXIT:
                // It also comes before a press, but the button is held then.
                if (e.getButtonState() == 0) {
                    send(e, LEFT, 0, -1, 0);
                }
                return true;
            case MotionEvent.ACTION_BUTTON_PRESS:
                if (isMouse(e)) {
                    send(e, PRESSED, 0, -1, e.getActionButton());
                }
                return true;
            case MotionEvent.ACTION_BUTTON_RELEASE:
                if (isMouse(e)) {
                    send(e, RELEASED, 0, -1, e.getActionButton());
                }
                return true;
            case MotionEvent.ACTION_SCROLL:
                activity.scroll(
                        e.getAxisValue(MotionEvent.AXIS_HSCROLL),
                        e.getAxisValue(MotionEvent.AXIS_VSCROLL),
                        e.getX(),
                        e.getY(),
                        e.getMetaState(),
                        e.getEventTime());
                return true;
            default:
                return super.onGenericMotionEvent(e);
        }
    }

    void setPointer(int type) {
        try {
            Class<?> icon = Class.forName("android.view.PointerIcon");
            Object shape = icon.getMethod("getSystemIcon", Context.class, int.class).invoke(null, getContext(), type);
            View.class.getMethod("setPointerIcon", icon).invoke(this, shape);
        } catch (ReflectiveOperationException e) {
            // Before Android 7 there is only the arrow.
        }
    }

    // Keys.

    @Override
    public boolean onKeyDown(int code, KeyEvent e) {
        return onKey(code, e, true) || super.onKeyDown(code, e);
    }

    @Override
    public boolean onKeyUp(int code, KeyEvent e) {
        return onKey(code, e, false) || super.onKeyUp(code, e);
    }

    @Override
    @SuppressWarnings("deprecation") // Old input methods still use it.
    public boolean onKeyMultiple(int code, int count, KeyEvent e) {
        if (code == KeyEvent.KEYCODE_UNKNOWN && e.getCharacters() != null) {
            activity.commit(e.getCharacters(), 1);
            return true;
        }
        return super.onKeyMultiple(code, count, e);
    }

    private static String text(int c) {
        return c > 0 && !Character.isISOControl(c) ? new String(Character.toChars(c)) : "";
    }

    private boolean onKey(int code, KeyEvent e, boolean down) {
        if (e.isSystem() && code != KeyEvent.KEYCODE_BACK && code != KeyEvent.KEYCODE_MENU) {
            return false;
        }
        int c = e.getUnicodeChar();
        boolean dead = (c & KeyCharacterMap.COMBINING_ACCENT) != 0;
        String typed = "";
        if (dead) {
            if (down) {
                accent = c & KeyCharacterMap.COMBINING_ACCENT_MASK;
            }
        } else if (c != 0) {
            int whole = down && accent != 0 ? KeyCharacterMap.getDeadChar(accent, c) : 0;
            typed = whole != 0 ? text(whole) : (down ? text(accent) : "") + text(c);
            if (down) {
                accent = 0;
            }
        }
        int others = KeyEvent.META_CTRL_MASK | KeyEvent.META_ALT_MASK | KeyEvent.META_META_MASK;
        String own = text(e.getUnicodeChar(e.getMetaState() & ~others) & KeyCharacterMap.COMBINING_ACCENT_MASK);
        String plain = text(e.getUnicodeChar(e.getMetaState() & KeyEvent.META_NUM_LOCK_ON) & KeyCharacterMap.COMBINING_ACCENT_MASK);
        return activity.key(
                down, code, e.getScanCode(), typed, own, plain, dead, e.getMetaState(), e.getRepeatCount() > 0, e.getEventTime());
    }

    /** Presses a key and lets it go, for those who have none. */
    void tap(int code, int meta) {
        long now = SystemClock.uptimeMillis();
        onKeyDown(code, new KeyEvent(now, now, KeyEvent.ACTION_DOWN, code, 0, meta));
        onKeyUp(code, new KeyEvent(now, now, KeyEvent.ACTION_UP, code, 0, meta));
    }

    // Text fields.

    void startField(int inputType, int imeOptions) {
        this.inputType = inputType;
        this.imeOptions = imeOptions;
        hasField = true;
        batch = 0;
        requestFocus();
        activity.keyboard().restartInput(this);
    }

    void stopField() {
        hasField = false;
        followsCaret = false;
        activity.keyboard().hideSoftInputFromWindow(getWindowToken(), 0);
        activity.keyboard().restartInput(this);
    }

    void updateField(boolean restart, float x, float y, float height) {
        caret[0] = x;
        caret[1] = y;
        caret[2] = height;
        if (restart) {
            // It asks for all of the text again.
            activity.keyboard().restartInput(this);
        } else {
            onFieldChanged();
        }
    }

    /** The selection may have changed, whoever did it. */
    void onFieldChanged() {
        if (batch > 0) {
            changed = true;
            return;
        }
        changed = false;
        if (!hasField) {
            return;
        }
        long selection = activity.fieldRange(false);
        long composing = activity.fieldRange(true);
        activity.keyboard()
                .updateSelection(this, start(selection), end(selection), start(composing), end(composing));
        if (followsCaret) {
            sendCaret();
        }
    }

    boolean onBatch(boolean begin) {
        if (begin) {
            batch++;
            return true;
        }
        batch = Math.max(0, batch - 1);
        if (batch == 0 && changed) {
            onFieldChanged();
        }
        return batch > 0;
    }

    void followCaret(boolean now, boolean always) {
        followsCaret = always;
        if (now || always) {
            sendCaret();
        }
    }

    private void sendCaret() {
        int[] place = new int[2];
        getLocationOnScreen(place);
        Matrix matrix = new Matrix();
        matrix.setTranslate(place[0], place[1]);
        float bottom = caret[1] + caret[2];
        long selection = activity.fieldRange(false);
        activity.keyboard()
                .updateCursorAnchorInfo(
                        this,
                        new CursorAnchorInfo.Builder()
                                .setMatrix(matrix)
                                .setSelectionRange(start(selection), end(selection))
                                .setInsertionMarkerLocation(
                                        caret[0], caret[1], bottom, bottom, CursorAnchorInfo.FLAG_HAS_VISIBLE_REGION)
                                .build());
    }

    static int start(long range) {
        return range < 0 ? -1 : (int) (range >> 32);
    }

    static int end(long range) {
        return range < 0 ? -1 : (int) range;
    }

    @Override
    public boolean onCheckIsTextEditor() {
        return hasField;
    }

    @Override
    public InputConnection onCreateInputConnection(EditorInfo info) {
        if (!hasField) {
            return null;
        }
        info.inputType = inputType;
        // Fields are always seen in their place.
        info.imeOptions = imeOptions | EditorInfo.IME_FLAG_NO_FULLSCREEN | EditorInfo.IME_FLAG_NO_EXTRACT_UI;
        long selection = activity.fieldRange(false);
        info.initialSelStart = start(selection);
        info.initialSelEnd = end(selection);
        info.initialCapsMode = 0;
        TextConnection connection = new TextConnection(activity, this);
        info.initialCapsMode = connection.getCursorCapsMode(inputType);
        return connection;
    }

    // Things dragged from other programs.

    @Override
    public boolean onDragEvent(DragEvent e) {
        switch (e.getAction()) {
            case DragEvent.ACTION_DRAG_STARTED:
                return true;
            case DragEvent.ACTION_DRAG_ENTERED:
                return true;
            case DragEvent.ACTION_DRAG_LOCATION:
                activity.dragged(0, e.getX(), e.getY(), null, null);
                return true;
            case DragEvent.ACTION_DRAG_EXITED:
                activity.dragged(1, 0, 0, null, null);
                return true;
            case DragEvent.ACTION_DROP:
                return onDrop(e);
            default:
                return super.onDragEvent(e);
        }
    }

    private boolean onDrop(DragEvent e) {
        final float x = e.getX();
        final float y = e.getY();
        ClipData data = e.getClipData();
        List<Uri> addresses = new ArrayList<>();
        StringBuilder text = new StringBuilder();
        for (int i = 0; data != null && i < data.getItemCount(); i++) {
            ClipData.Item item = data.getItemAt(i);
            if (item.getUri() != null) {
                addresses.add(item.getUri());
            } else if (item.getText() != null) {
                text.append(item.getText());
            }
        }
        if (addresses.isEmpty()) {
            activity.dragged(2, x, y, new String[0], text.toString());
            return text.length() > 0;
        }
        try {
            // From Android 7 on, files of others can only be read with this.
            activity.getClass().getMethod("requestDragAndDropPermissions", DragEvent.class).invoke(activity, e);
        } catch (ReflectiveOperationException ex) {
            // Not needed before.
        }
        activity.files().copy(addresses.toArray(new Uri[0]), new Files.Done() {
            @Override
            public void done(String[] paths) {
                activity.dragged(2, x, y, paths, null);
            }
        });
        return true;
    }

    // Accessibility.

    @Override
    public AccessibilityNodeProvider getAccessibilityNodeProvider() {
        return new AccessibilityNodeProvider() {
            @Override
            public AccessibilityNodeInfo createAccessibilityNodeInfo(int id) {
                return activity.nodeInfo(MosaicView.this, id);
            }

            @Override
            public AccessibilityNodeInfo findFocus(int kind) {
                return activity.nodeFocus(MosaicView.this, kind);
            }

            @Override
            public boolean performAction(int id, int action, Bundle arguments) {
                return activity.nodeAction(MosaicView.this, id, action, arguments);
            }
        };
    }

    @Override
    public boolean dispatchHoverEvent(MotionEvent e) {
        AccessibilityManager manager =
                (AccessibilityManager) getContext().getSystemService(Context.ACCESSIBILITY_SERVICE);
        // Somebody finds out by touch what is on the screen.
        if (manager.isTouchExplorationEnabled()
                && !e.isFromSource(InputDevice.SOURCE_MOUSE)
                && activity.nodeHover(this, e.getActionMasked(), e.getX(), e.getY())) {
            return true;
        }
        return super.dispatchHoverEvent(e);
    }
}
