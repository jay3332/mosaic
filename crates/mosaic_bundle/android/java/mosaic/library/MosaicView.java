package mosaic.library;

import android.content.Context;
import android.content.res.Configuration;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Rect;
import android.os.Build;
import android.text.InputType;
import android.util.AttributeSet;
import android.view.InputDevice;
import android.view.KeyCharacterMap;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.PointerIcon;
import android.view.View;
import android.view.accessibility.AccessibilityNodeProvider;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputMethodManager;
import java.nio.ByteBuffer;

/** Shows an instance of a component. Each component has a class of its own that extends this one, with its properties and events. */
public abstract class MosaicView extends View {
    /** Hears what the component wants from the system. */
    public interface OnAsk {
        /**
         * @param what "open" with an address, "copy", "share", "tap" with what it says such as "success", "title", "close", or "notify" with a title
         *     and a text in two lines
         * @return whether that is done. If not, the first four happen as usual, and the others don't.
         */
        boolean call(String what, String text);
    }

    /** `call` hears what all components of this library want from the system. Null for nobody. */
    public static void onAsk(OnAsk call) {
        Loop.onAsk = call;
    }

    // As in `view.h`.
    private static final int MOVE = 0;
    private static final int DOWN = 1;
    private static final int UP = 2;
    private static final int LEAVE = 3;
    private static final int CANCEL = 4;
    private static final int MOUSE = 0;
    private static final int TOUCH = 1;
    private static final int PEN = 2;

    /** How far one step of a wheel goes, in dp. */
    private static final float STEP = 48;

    /** 0 in a preview of the layout, where no library can be loaded, and after `close`. */
    private long instance;

    private final float scale = getResources().getDisplayMetrics().density;
    private Bitmap bitmap;
    /** The size that the instance knows, in pixels. */
    private int width;
    private int height;
    /** The size that it would like, in dp. */
    private final float[] natural = new float[2];
    /** Whether something here follows from that size. */
    private boolean isWrapped;
    private final int[] size = new int[2];
    private final Runnable picture = this::picture;
    private boolean isAsked;
    /** The button of a mouse that is down. */
    private int button;
    /** An accent that waits for its letter. */
    private int accent;
    private String cursor = "arrow";
    private final Nodes nodes = new Nodes(this);

    /** The text field with the focus, or null, as the input method knows it. */
    private Field field;
    /** Somebody has touched the field, so the keyboard comes back if it was put away. */
    private boolean wantsKeyboard;
    private TextConnection connection;

    MosaicView(Context context, AttributeSet attributes, int component) {
        super(context, attributes);
        setFocusable(true);
        setFocusableInTouchMode(true);
        if (Build.VERSION.SDK_INT >= 26) {
            // The caret says enough.
            setDefaultFocusHighlightEnabled(false);
        }
        if (!isInEditMode()) {
            instance = Loop.make(this, component);
        }
    }

    /** Frees the instance at once. Otherwise that happens some time after nobody has the view any more. */
    public void close() {
        Loop.check();
        long gone = instance;
        instance = 0;
        removeCallbacks(picture);
        bitmap = null;
        Loop.free(gone);
        invalidate();
    }

    long instance() {
        return instance;
    }

    void set(int property, Object value) {
        Loop.check();
        if (instance == 0) {
            return;
        }
        if (!Native.set(instance, property, Struct.given(value))) {
            throw new IllegalArgumentException("the property can't be " + value);
        }
        Loop.soon();
    }

    void hear(int event, Object[] values) {}

    static Object call(int function, Object[] values) {
        Loop.check();
        Object result = Native.call(function, Struct.all(values));
        Loop.soon();
        return result;
    }

    // Pictures.

    private boolean isSeen() {
        return instance != 0 && isAttachedToWindow() && getWindowVisibility() == VISIBLE && width > 0 && height > 0;
    }

    /** Something has happened: asks for the next picture if there has to be one. */
    void follow() {
        if (!isSeen()) {
            return;
        }
        double wait = Native.nextFrame(instance);
        if (wait <= 0) {
            if (!isAsked) {
                isAsked = true;
                removeCallbacks(picture);
                postOnAnimation(picture);
            }
        } else if (wait < Integer.MAX_VALUE && !isAsked) {
            removeCallbacks(picture);
            postDelayed(picture, (long) Math.ceil(wait));
        }
    }

    private void picture() {
        isAsked = false;
        if (isSeen()) {
            draw();
            Loop.soon();
        }
    }

    /** Brings the picture up to date, and everything that is known of it. */
    void draw() {
        ByteBuffer pixels = Native.frame(instance, size);
        // An event may have closed it.
        if (instance == 0) {
            return;
        }
        if (pixels != null) {
            if (bitmap == null || bitmap.getWidth() != size[0] || bitmap.getHeight() != size[1]) {
                bitmap = Bitmap.createBitmap(size[0], size[1], Bitmap.Config.ARGB_8888);
            }
            // Both have red, green, blue and alpha, with the colors multiplied by alpha.
            bitmap.copyPixelsFromBuffer(pixels);
            invalidate();
        }
        float wide = natural[0];
        float high = natural[1];
        Native.natural(instance, natural);
        if (isWrapped && (natural[0] != wide || natural[1] != high) && !isInLayout()) {
            requestLayout();
        }
        followField();
        nodes.follow();
        String now = Native.cursor(instance);
        if (!now.equals(cursor)) {
            cursor = now;
            setPointer(now);
        }
    }

    private void resize(int width, int height) {
        if (instance != 0 && width > 0 && height > 0 && (width != this.width || height != this.height)) {
            this.width = width;
            this.height = height;
            Native.resize(instance, width / scale, height / scale, scale);
            draw();
        }
    }

    @Override
    protected void onMeasure(int widthSpec, int heightSpec) {
        int wide = MeasureSpec.getSize(widthSpec);
        int high = MeasureSpec.getSize(heightSpec);
        int wideMode = MeasureSpec.getMode(widthSpec);
        int highMode = MeasureSpec.getMode(heightSpec);
        isWrapped = wideMode != MeasureSpec.EXACTLY || highMode != MeasureSpec.EXACTLY;
        if (instance == 0) {
            wide = wideMode == MeasureSpec.UNSPECIFIED ? 0 : wide;
            high = highMode == MeasureSpec.EXACTLY ? high : 0;
        } else if (isWrapped) {
            if (wideMode == MeasureSpec.UNSPECIFIED) {
                wide = getResources().getDisplayMetrics().widthPixels;
            }
            // The height is known once there is a picture that is as wide.
            int about = highMode == MeasureSpec.EXACTLY ? high : Math.max(height, 1);
            look(wide, about);
            if (wideMode != MeasureSpec.EXACTLY) {
                wide = Math.min(wide, pixels(natural[0]));
                look(wide, about);
            }
            if (highMode != MeasureSpec.EXACTLY) {
                int wanted = pixels(natural[1]);
                high = highMode == MeasureSpec.AT_MOST ? Math.min(high, wanted) : wanted;
            }
        }
        setMeasuredDimension(wide, high);
    }

    /** What the component would like at this width. */
    private void look(int wide, int high) {
        if (wide == width) {
            // A property may have changed since the last picture.
            draw();
        } else {
            resize(wide, high);
        }
    }

    private int pixels(float dp) {
        return (int) Math.ceil(dp * scale - 0.01);
    }

    @Override
    protected void onLayout(boolean changed, int left, int top, int right, int bottom) {
        resize(right - left, bottom - top);
        Loop.soon();
    }

    @Override
    protected void onDraw(Canvas canvas) {
        if (bitmap != null) {
            canvas.drawBitmap(bitmap, 0, 0, null);
        }
    }

    @Override
    protected void onAttachedToWindow() {
        super.onAttachedToWindow();
        look();
    }

    @Override
    protected void onDetachedFromWindow() {
        super.onDetachedFromWindow();
        look();
    }

    @Override
    protected void onWindowVisibilityChanged(int visibility) {
        super.onWindowVisibilityChanged(visibility);
        look();
    }

    @Override
    protected void onConfigurationChanged(Configuration now) {
        super.onConfigurationChanged(now);
        look();
    }

    private void look() {
        if (instance != 0) {
            Loop.look(getContext());
            Native.visible(instance, isAttachedToWindow() && getWindowVisibility() == VISIBLE);
            Loop.soon();
        }
    }

    // Pointers.

    private static int held(int meta) {
        return ((meta & KeyEvent.META_SHIFT_ON) != 0 ? 1 : 0)
                | ((meta & KeyEvent.META_CTRL_ON) != 0 ? 2 : 0)
                | ((meta & KeyEvent.META_ALT_ON) != 0 ? 4 : 0)
                | ((meta & KeyEvent.META_META_ON) != 0 ? 8 : 0);
    }

    private void point(MotionEvent e, int action, int index) {
        int tool = e.getToolType(index);
        int kind = tool == MotionEvent.TOOL_TYPE_MOUSE ? MOUSE : tool == MotionEvent.TOOL_TYPE_FINGER ? TOUCH : PEN;
        if (instance != 0) {
            Native.pointer(
                    instance, action, e.getX(index) / scale, e.getY(index) / scale, kind, e.getPointerId(index), button, held(e.getMetaState()));
        }
    }

    @Override
    public boolean onTouchEvent(MotionEvent e) {
        if (instance == 0) {
            return false;
        }
        switch (e.getActionMasked()) {
            case MotionEvent.ACTION_DOWN:
                int buttons = e.getButtonState();
                button = (buttons & MotionEvent.BUTTON_SECONDARY) != 0 ? 1 : (buttons & MotionEvent.BUTTON_TERTIARY) != 0 ? 2 : 0;
                // Otherwise movements wait for the next picture, and the answer to them for the one after.
                requestUnbufferedDispatch(e);
                point(e, DOWN, 0);
                break;
            case MotionEvent.ACTION_POINTER_DOWN:
                point(e, DOWN, e.getActionIndex());
                break;
            case MotionEvent.ACTION_UP:
                // Not earlier: it may become a scroll of what is around this view.
                requestFocus();
                wantsKeyboard = true;
                point(e, UP, 0);
                break;
            case MotionEvent.ACTION_POINTER_UP:
                point(e, UP, e.getActionIndex());
                break;
            case MotionEvent.ACTION_MOVE:
            case MotionEvent.ACTION_CANCEL:
                for (int i = 0; i < e.getPointerCount(); i++) {
                    point(e, e.getActionMasked() == MotionEvent.ACTION_MOVE ? MOVE : CANCEL, i);
                }
                break;
            default:
                return super.onTouchEvent(e);
        }
        Loop.soon();
        return true;
    }

    @Override
    public boolean onGenericMotionEvent(MotionEvent e) {
        if (instance == 0 || !e.isFromSource(InputDevice.SOURCE_CLASS_POINTER)) {
            return super.onGenericMotionEvent(e);
        }
        switch (e.getActionMasked()) {
            case MotionEvent.ACTION_HOVER_ENTER:
            case MotionEvent.ACTION_HOVER_MOVE:
                point(e, MOVE, 0);
                break;
            case MotionEvent.ACTION_HOVER_EXIT:
                // It also comes before a press, but the button is held then.
                if (e.getButtonState() == 0) {
                    point(e, LEAVE, 0);
                }
                break;
            case MotionEvent.ACTION_SCROLL:
                float right = e.getAxisValue(MotionEvent.AXIS_HSCROLL) * STEP;
                float down = -e.getAxisValue(MotionEvent.AXIS_VSCROLL) * STEP;
                Loop.soon();
                return Native.scroll(instance, e.getX() / scale, e.getY() / scale, right, down, held(e.getMetaState()))
                        || super.onGenericMotionEvent(e);
            default:
                return super.onGenericMotionEvent(e);
        }
        Loop.soon();
        return true;
    }

    private void setPointer(String name) {
        if (Build.VERSION.SDK_INT < 24) {
            return;
        }
        int type;
        switch (name) {
            case "pointer":
                type = PointerIcon.TYPE_HAND;
                break;
            case "text":
                type = PointerIcon.TYPE_TEXT;
                break;
            case "grab":
                type = PointerIcon.TYPE_GRAB;
                break;
            case "grabbing":
                type = PointerIcon.TYPE_GRABBING;
                break;
            case "crosshair":
                type = PointerIcon.TYPE_CROSSHAIR;
                break;
            case "resize_horizontal":
                type = PointerIcon.TYPE_HORIZONTAL_DOUBLE_ARROW;
                break;
            case "resize_vertical":
                type = PointerIcon.TYPE_VERTICAL_DOUBLE_ARROW;
                break;
            case "wait":
                type = PointerIcon.TYPE_WAIT;
                break;
            case "hidden":
                type = PointerIcon.TYPE_NULL;
                break;
            default:
                type = PointerIcon.TYPE_DEFAULT;
                break;
        }
        setPointerIcon(PointerIcon.getSystemIcon(getContext(), type));
    }

    // Keys and the focus.

    @Override
    protected void onFocusChanged(boolean hasFocus, int direction, Rect from) {
        super.onFocusChanged(hasFocus, direction, from);
        if (instance == 0) {
            return;
        }
        Native.focus(instance, hasFocus && hasWindowFocus());
        if (hasFocus && (direction == FOCUS_FORWARD || direction == FOCUS_BACKWARD)) {
            // The view in it that had the focus last still has it. Tab comes in at an end all the same.
            Native.blur(instance);
            Native.key(instance, direction == FOCUS_FORWARD ? "tab" : "shift+tab");
        }
        Loop.soon();
    }

    @Override
    public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        if (instance != 0) {
            Native.focus(instance, hasFocus && isFocused());
            Loop.soon();
        }
    }

    private static String text(int c) {
        return c > 0 && !Character.isISOControl(c) ? new String(Character.toChars(c)) : "";
    }

    /** Such as "enter" or "a", or nothing for a key that a component has no use for. */
    private static String name(int code, KeyEvent e) {
        switch (code) {
            case KeyEvent.KEYCODE_ENTER:
            case KeyEvent.KEYCODE_NUMPAD_ENTER:
            case KeyEvent.KEYCODE_DPAD_CENTER:
                return "enter";
            case KeyEvent.KEYCODE_TAB:
                return "tab";
            case KeyEvent.KEYCODE_SPACE:
                return "space";
            case KeyEvent.KEYCODE_ESCAPE:
                return "escape";
            case KeyEvent.KEYCODE_DEL:
                return "backspace";
            case KeyEvent.KEYCODE_FORWARD_DEL:
                return "delete";
            case KeyEvent.KEYCODE_DPAD_UP:
                return "up";
            case KeyEvent.KEYCODE_DPAD_DOWN:
                return "down";
            case KeyEvent.KEYCODE_DPAD_LEFT:
                return "left";
            case KeyEvent.KEYCODE_DPAD_RIGHT:
                return "right";
            case KeyEvent.KEYCODE_MOVE_HOME:
                return "home";
            case KeyEvent.KEYCODE_MOVE_END:
                return "end";
            case KeyEvent.KEYCODE_PAGE_UP:
                return "page_up";
            case KeyEvent.KEYCODE_PAGE_DOWN:
                return "page_down";
            case KeyEvent.KEYCODE_INSERT:
                return "insert";
            case KeyEvent.KEYCODE_MENU:
                return "menu";
            default:
                if (code >= KeyEvent.KEYCODE_F1 && code <= KeyEvent.KEYCODE_F12) {
                    return "f" + (code - KeyEvent.KEYCODE_F1 + 1);
                }
                return text(e.getUnicodeChar(0) & KeyCharacterMap.COMBINING_ACCENT_MASK).toLowerCase(java.util.Locale.ROOT);
        }
    }

    /** Presses a key with what is held down, and lets it go. */
    boolean press(String name, int meta) {
        int held = held(meta);
        String keys = ((held & 2) != 0 ? "control+" : "") + ((held & 4) != 0 ? "alt+" : "") + ((held & 1) != 0 ? "shift+" : "")
                + ((held & 8) != 0 ? "meta+" : "");
        if (name.equals("v") && (held & 2) != 0 || name.equals("insert") && (held & 1) != 0) {
            Loop.readClipboard();
        }
        Loop.soon();
        return instance != 0 && Native.key(instance, keys + name);
    }

    @Override
    public boolean onKeyDown(int code, KeyEvent e) {
        if (instance == 0 || e.isSystem() && code != KeyEvent.KEYCODE_MENU) {
            return super.onKeyDown(code, e);
        }
        String name = name(code, e);
        if (!name.isEmpty() && press(name, e.getMetaState())) {
            return true;
        }
        int c = e.getUnicodeChar();
        if ((c & KeyCharacterMap.COMBINING_ACCENT) != 0) {
            accent = c & KeyCharacterMap.COMBINING_ACCENT_MASK;
            return true;
        }
        int whole = accent != 0 && c != 0 ? KeyCharacterMap.getDeadChar(accent, c) : 0;
        String typed = whole != 0 ? text(whole) : c == 0 ? "" : text(accent) + text(c);
        accent = c == 0 ? accent : 0;
        // With Control, `getUnicodeChar` gives nothing.
        return !typed.isEmpty() && instance != 0 && Native.type(instance, typed) || super.onKeyDown(code, e);
    }

    // The text field.

    /** What an input method knows of a field. Its places count the units of UTF-16, and those of the library code points. */
    static final class Field {
        final String text;
        final String kind;
        final int from;
        final int to;
        final boolean hasLines;

        Field(Object[] told) {
            text = (String) told[0];
            kind = (String) told[1];
            int[] numbers = (int[]) told[2];
            from = units(numbers[0]);
            to = units(numbers[1]);
            hasLines = numbers[2] != 0;
        }

        /** Its text isn't told. */
        boolean isSecret() {
            return kind.equals("password") || kind.equals("new_password");
        }

        private int units(int points) {
            return text.offsetByCodePoints(0, Math.min(points, text.codePointCount(0, text.length())));
        }

        int points(int units) {
            return text.codePointCount(0, Math.max(0, Math.min(units, text.length())));
        }

        int inputType() {
            int plain = InputType.TYPE_CLASS_TEXT;
            switch (kind) {
                case "email":
                    return plain | InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS;
                case "url":
                    return plain | InputType.TYPE_TEXT_VARIATION_URI;
                case "phone":
                    return InputType.TYPE_CLASS_PHONE;
                case "number":
                case "one_time_code":
                    return InputType.TYPE_CLASS_NUMBER;
                case "decimal":
                    return InputType.TYPE_CLASS_NUMBER | InputType.TYPE_NUMBER_FLAG_DECIMAL | InputType.TYPE_NUMBER_FLAG_SIGNED;
                case "password":
                case "new_password":
                    return plain | InputType.TYPE_TEXT_VARIATION_PASSWORD;
                case "name":
                    return plain | InputType.TYPE_TEXT_VARIATION_PERSON_NAME | InputType.TYPE_TEXT_FLAG_CAP_WORDS;
                case "username":
                    return plain | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS;
                default:
                    return plain | InputType.TYPE_TEXT_FLAG_AUTO_CORRECT | InputType.TYPE_TEXT_FLAG_CAP_SENTENCES
                            | (hasLines ? InputType.TYPE_TEXT_FLAG_MULTI_LINE : 0);
            }
        }
    }

    Field field() {
        return field;
    }

    private InputMethodManager keyboard() {
        return (InputMethodManager) getContext().getSystemService(Context.INPUT_METHOD_SERVICE);
    }

    /** Tells the input method what has become of the field. */
    private void followField() {
        Object[] told = Native.field(instance);
        Field now = told == null ? null : new Field(told);
        Field then = field;
        field = now;
        if (now == null) {
            if (then != null) {
                keyboard().restartInput(this);
                if (isFocused()) {
                    keyboard().hideSoftInputFromWindow(getWindowToken(), 0);
                }
            }
            wantsKeyboard = false;
            return;
        }
        boolean isNew = then == null || !then.kind.equals(now.kind) || then.hasLines != now.hasLines;
        boolean isOurs = connection != null && connection.isWriting();
        if (isNew || (!isOurs && !now.text.equals(then.text))) {
            // It asks for everything again.
            keyboard().restartInput(this);
        } else if (connection != null && (now.from != then.from || now.to != then.to || isOurs)) {
            connection.tell();
        }
        if (isNew || wantsKeyboard) {
            // A field can take the focus by itself.
            requestFocus();
            keyboard().showSoftInput(this, 0);
        }
        wantsKeyboard = false;
    }

    void tell(int from, int to, int composedFrom, int composedTo) {
        keyboard().updateSelection(this, from, to, composedFrom, composedTo);
    }

    @Override
    public boolean onCheckIsTextEditor() {
        return field != null;
    }

    @Override
    public InputConnection onCreateInputConnection(EditorInfo info) {
        if (field == null) {
            connection = null;
            return null;
        }
        info.inputType = field.inputType();
        info.imeOptions = EditorInfo.IME_FLAG_NO_FULLSCREEN | EditorInfo.IME_FLAG_NO_EXTRACT_UI
                | (field.hasLines ? EditorInfo.IME_FLAG_NO_ENTER_ACTION
                        : field.kind.equals("search") ? EditorInfo.IME_ACTION_SEARCH : EditorInfo.IME_ACTION_DONE);
        info.initialSelStart = Math.min(field.from, field.to);
        info.initialSelEnd = Math.max(field.from, field.to);
        connection = new TextConnection(this);
        info.initialCapsMode = connection.getCursorCapsMode(info.inputType);
        return connection;
    }

    // Screen readers.

    @Override
    public AccessibilityNodeProvider getAccessibilityNodeProvider() {
        return instance == 0 ? null : nodes;
    }

    @Override
    protected boolean dispatchHoverEvent(MotionEvent e) {
        return instance != 0 && nodes.hover(e, e.getX() / scale, e.getY() / scale) || super.dispatchHoverEvent(e);
    }

    float scale() {
        return scale;
    }
}
