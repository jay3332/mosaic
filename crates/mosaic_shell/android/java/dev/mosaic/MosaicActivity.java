package dev.mosaic;

import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ActivityInfo;
import android.content.pm.PackageManager;
import android.content.res.Configuration;
import android.graphics.PixelFormat;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.provider.Settings;
import android.util.DisplayMetrics;
import android.util.Log;
import android.view.Choreographer;
import android.view.HapticFeedbackConstants;
import android.view.KeyEvent;
import android.view.Surface;
import android.view.SurfaceHolder;
import android.view.View;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowManager;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.inputmethod.InputMethodManager;
import java.lang.reflect.InvocationHandler;
import java.lang.reflect.Method;
import java.lang.reflect.Proxy;
import java.util.Locale;

/**
 * The activity of a program that draws its own pixels: it hands everything that happens to native code, and does what that asks for.
 *
 * <p>The manifest names the library with the program: {@code <meta-data android:name="dev.mosaic.library" android:value="..."/>} in the
 * {@code <activity>} element. The activity handles all changes of the configuration itself, so the manifest has to list them.
 *
 * <p>All methods are called on the main thread.
 */
public class MosaicActivity extends Activity
        implements SurfaceHolder.Callback2, Choreographer.FrameCallback, View.OnApplyWindowInsetsListener {
    private MosaicView view;
    private Files files;
    /** Only there when the program has shown a notification. */
    private Notes notes;
    /** Null until the program asks where the device is. */
    private Position position;
    private boolean framePosted;
    private boolean fullscreen;
    /** The keyboard is to be shown as soon as the window has the focus. */
    private boolean wantsKeyboard;
    private float rate = 60;
    private int frames;

    // What happened, for native code.

    /** Runs the program's main function, which only says what to run. The program registers the other methods below before. */
    private static native void main();

    private native void created(float density, int width, int height);

    private native void destroyed();

    /** What bars and the keyboard cover, in pixels of the screen. */
    private native void insets(float density, int left, int top, int right, int bottom, int keyboard);

    private native void surface(Surface surface, int width, int height);

    /** Draws at once when {@code time} is 0. Otherwise it is the time of the picture that is being made. */
    private native void frame(long time, float rate);

    private native void started(boolean on);

    private native void focused(boolean on);

    private native void lowMemory();

    /** The accent is a color, or 0 where the system has none. */
    private native void appearance(boolean dark, boolean reducedMotion, boolean highContrast, int accent, float textScale, String language);

    private native void opened(String address);

    private native void clipboard(int request, String text);

    native void chosen(int request, String[] paths);

    /** What happened to a notification: see {@link Notes}. */
    native void notification(int number, int event);

    /** Whether the program may know where the device is: 0, or why not, as in {@link Position}. */
    native void locationAllowed(int why);

    /** Where the device is, if {@code why} is 0. The accuracy is less than 0 if nobody knows it. */
    native void located(int why, double latitude, double longitude, double accuracy, long time);

    /** The user wants to see what a notification of another run is about. */
    private native void place(String place);

    /** Phases: 0 over the window, 1 gone, 2 dropped. */
    native void dragged(int phase, float x, float y, String[] paths, String text);

    /** Phases: 0 moved, 1 pressed, 2 released, 3 left, 4 cancelled. */
    native void pointer(
            int phase,
            int tool,
            int id,
            float x,
            float y,
            float pressure,
            float tilt,
            float orientation,
            int buttons,
            int button,
            int meta,
            long time);

    native void scroll(float dx, float dy, float x, float y, int meta, long time);

    /** Whether the program takes the key. */
    native boolean key(
            boolean down, int code, int scan, String typed, String own, String plain, boolean dead, int meta, boolean repeat, long time);

    native void commit(String text, int caret);

    native void compose(String text, int caret);

    native void composeRange(int start, int end);

    native void finishComposing();

    native void deleteAround(int before, int after);

    native void select(int start, int end);

    native String fieldText();

    /** The selection of the field, or what is being composed in it: the start in the upper half, and the end in the lower. -1 without one. */
    native long fieldRange(boolean composing);

    native AccessibilityNodeInfo nodeInfo(View host, int id);

    native AccessibilityNodeInfo nodeFocus(View host, int kind);

    native boolean nodeAction(View host, int id, int action, Bundle arguments);

    native boolean nodeHover(View host, int action, float x, float y);

    // The life of the activity.

    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        System.loadLibrary(library());
        main();
        requestWindowFeature(Window.FEATURE_NO_TITLE);
        Window window = getWindow();
        window.addFlags(WindowManager.LayoutParams.FLAG_DRAWS_SYSTEM_BAR_BACKGROUNDS);
        window.setStatusBarColor(0);
        // Before Android 8 the buttons for going back are always white, so they need something dark behind them.
        window.setNavigationBarColor(Build.VERSION.SDK_INT < 26 ? 0x66000000 : 0);
        window.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE);
        // The surface covers everything.
        window.setBackgroundDrawable(null);
        files = new Files(this);
        view = new MosaicView(this);
        view.getHolder().setFormat(PixelFormat.RGBX_8888);
        view.getHolder().addCallback(this);
        view.setOnApplyWindowInsetsListener(this);
        setContentView(view);
        updateBars();
        view.requestFocus();
        sendAppearance();
        DisplayMetrics screen = getResources().getDisplayMetrics();
        created(screen.density, screen.widthPixels, screen.heightPixels);
        handleBack();
        if (saved == null) {
            sendIntent(getIntent());
        }
    }

    /** Since Android 13 programs say beforehand that they deal with going back, and newer systems send no key to those that don't. */
    private void handleBack() {
        if (Build.VERSION.SDK_INT < 33) {
            return;
        }
        InvocationHandler handler = new InvocationHandler() {
            @Override
            public Object invoke(Object proxy, Method method, Object[] arguments) {
                switch (method.getName()) {
                    case "onBackInvoked":
                        view.tap(KeyEvent.KEYCODE_BACK, 0);
                        return null;
                    case "hashCode":
                        return System.identityHashCode(proxy);
                    case "equals":
                        return proxy == arguments[0];
                    default:
                        return "MosaicActivity";
                }
            }
        };
        try {
            Class<?> type = Class.forName("android.window.OnBackInvokedCallback");
            Object callback = Proxy.newProxyInstance(getClass().getClassLoader(), new Class<?>[] {type}, handler);
            Object dispatcher = Activity.class.getMethod("getOnBackInvokedDispatcher").invoke(this);
            Class.forName("android.window.OnBackInvokedDispatcher")
                    .getMethod("registerOnBackInvokedCallback", int.class, type)
                    .invoke(dispatcher, 0, callback);
        } catch (ReflectiveOperationException e) {
            Log.w("mosaic", "can't handle going back", e);
        }
    }

    private String library() {
        try {
            ActivityInfo info =
                    getPackageManager().getActivityInfo(getComponentName(), PackageManager.GET_META_DATA);
            String name = info.metaData == null ? null : info.metaData.getString("dev.mosaic.library");
            if (name != null) {
                return name;
            }
        } catch (PackageManager.NameNotFoundException e) {
            // Falls through: without the activity in the manifest there is no name either.
        }
        throw new IllegalStateException("the manifest needs the meta-data \"dev.mosaic.library\"");
    }

    @Override
    protected void onStart() {
        super.onStart();
        // Not all settings tell when they change, but the user has to leave to change them.
        sendAppearance();
        started(true);
    }

    @Override
    protected void onStop() {
        started(false);
        super.onStop();
    }

    @Override
    protected void onDestroy() {
        Choreographer.getInstance().removeFrameCallback(this);
        if (notes != null) {
            notes.end();
        }
        if (position != null) {
            position.stop();
        }
        destroyed();
        super.onDestroy();
    }

    @Override
    public void onWindowFocusChanged(boolean on) {
        super.onWindowFocusChanged(on);
        if (on) {
            // The system may have brought them back.
            updateBars();
            // The input method hears of the focus only after this.
            view.post(new Runnable() {
                @Override
                public void run() {
                    if (wantsKeyboard) {
                        showKeyboard();
                    }
                }
            });
        }
        focused(on);
    }

    @Override
    public void onTrimMemory(int level) {
        super.onTrimMemory(level);
        if (level == TRIM_MEMORY_RUNNING_CRITICAL || level == TRIM_MEMORY_COMPLETE) {
            lowMemory();
        }
    }

    @Override
    public void onConfigurationChanged(Configuration configuration) {
        super.onConfigurationChanged(configuration);
        sendAppearance();
        updateBars();
        view.requestApplyInsets();
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        sendIntent(intent);
    }

    @Override
    protected void onActivityResult(int request, int result, Intent data) {
        if (!files.onResult(request, result == RESULT_OK ? data : null)) {
            super.onActivityResult(request, result, data);
        }
    }

    @Override
    public void onRequestPermissionsResult(int request, String[] permissions, int[] results) {
        if (position != null && request == Position.QUESTION) {
            position.onAnswer();
        } else if (notes == null || !notes.onAnswer(request)) {
            super.onRequestPermissionsResult(request, permissions, results);
        }
    }

    private void sendIntent(Intent intent) {
        if (intent != null && Notes.isAbout(intent)) {
            // One of another run starts the program, and says where to.
            if (notes == null || !notes.onUsed(intent)) {
                String place = Notes.placeOf(this, intent);
                if (place != null) {
                    place(place);
                }
            }
            return;
        }
        Uri address = intent == null ? null : intent.getData();
        if (address == null || !Intent.ACTION_VIEW.equals(intent.getAction())) {
            return;
        }
        if (address.getScheme() != null && !address.getScheme().equals("content") && !address.getScheme().equals("file")) {
            opened(address.toString());
            return;
        }
        files.copy(new Uri[] {address}, new Files.Done() {
            @Override
            public void done(String[] paths) {
                for (String path : paths) {
                    opened(path);
                }
            }
        });
    }

    private boolean isDark() {
        int mode = getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK;
        return mode == Configuration.UI_MODE_NIGHT_YES;
    }

    private void sendAppearance() {
        float speed = Settings.Global.getFloat(getContentResolver(), Settings.Global.ANIMATOR_DURATION_SCALE, 1);
        float textScale = getResources().getConfiguration().fontScale;
        appearance(isDark(), speed == 0, isContrastHigh(), accent(), textScale, Locale.getDefault().toLanguageTag());
    }

    /** The color that the system makes from the wallpaper or that the user has chosen, in the shade that its own programs use. */
    private int accent() {
        if (Build.VERSION.SDK_INT < 31) {
            return 0;
        }
        int color = getResources().getIdentifier(isDark() ? "system_accent1_200" : "system_accent1_600", "color", "android");
        return color == 0 ? 0 : getColor(color);
    }

    private boolean isContrastHigh() {
        try {
            if (Settings.Secure.getInt(getContentResolver(), "high_text_contrast_enabled", 0) != 0) {
                return true;
            }
        } catch (SecurityException e) {
            // Not everybody may ask everywhere.
        }
        if (Build.VERSION.SDK_INT < 34) {
            return false;
        }
        try {
            Object manager = getSystemService(Context.UI_MODE_SERVICE);
            return (Float) manager.getClass().getMethod("getContrast").invoke(manager) >= 0.5f;
        } catch (ReflectiveOperationException e) {
            return false;
        }
    }

    // The surface and what covers it.

    @Override
    public void surfaceCreated(SurfaceHolder holder) {}

    @Override
    public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {
        surface(holder.getSurface(), width, height);
        view.requestApplyInsets();
    }

    @Override
    public void surfaceDestroyed(SurfaceHolder holder) {
        surface(null, 0, 0);
    }

    @Override
    public void surfaceRedrawNeeded(SurfaceHolder holder) {
        readRate();
        frame(0, rate);
    }

    @Override
    public void doFrame(long time) {
        framePosted = false;
        // It changes with what is on the screen, but asking every time costs too much.
        if (++frames % 64 == 0) {
            readRate();
        }
        frame(time, rate);
    }

    @SuppressWarnings("deprecation") // The replacement is newer than some of the systems that this runs on.
    private void readRate() {
        rate = getWindowManager().getDefaultDisplay().getRefreshRate();
    }

    @Override
    @SuppressWarnings("deprecation") // As above.
    public WindowInsets onApplyWindowInsets(View v, WindowInsets insets) {
        int left = insets.getSystemWindowInsetLeft();
        int top = insets.getSystemWindowInsetTop();
        int right = insets.getSystemWindowInsetRight();
        int bottom = insets.getSystemWindowInsetBottom();
        // The keyboard counts as part of the bars, but not of those that stay. Before Android 11 views aren't told of these, only the window is.
        WindowInsets all = v.getRootWindowInsets();
        int stays = (all != null ? all : insets).getStableInsetBottom();
        int bar = Math.min(bottom, stays);
        int keyboard = bottom > stays ? bottom : 0;
        int[] cutout = cutout(insets);
        insets(
                getResources().getDisplayMetrics().density,
                Math.max(left, cutout[0]),
                Math.max(top, cutout[1]),
                Math.max(right, cutout[2]),
                Math.max(bar, cutout[3]),
                keyboard);
        return insets;
    }

    /** What a camera or the like covers. Android 9 and later know that. */
    private static int[] cutout(WindowInsets insets) {
        int[] covered = new int[4];
        try {
            Object cutout = WindowInsets.class.getMethod("getDisplayCutout").invoke(insets);
            if (cutout != null) {
                String[] sides = {"Left", "Top", "Right", "Bottom"};
                for (int i = 0; i < 4; i++) {
                    Object inset = cutout.getClass().getMethod("getSafeInset" + sides[i]).invoke(cutout);
                    covered[i] = (Integer) inset;
                }
            }
        } catch (ReflectiveOperationException e) {
            // An older system, on which there are none or nobody knows.
        }
        return covered;
    }

    @SuppressWarnings("deprecation")
    private void updateBars() {
        final int lightNavigationBar = 0x10;
        int flags =
                View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                        | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                        | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION;
        if (!isDark()) {
            flags |= View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR | lightNavigationBar;
        }
        if (fullscreen) {
            flags |=
                    View.SYSTEM_UI_FLAG_FULLSCREEN
                            | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                            | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY;
        }
        view.setSystemUiVisibility(flags);
    }

    // What native code asks for.

    View host() {
        return view;
    }

    void requestFrame() {
        if (!framePosted) {
            framePosted = true;
            Choreographer.getInstance().postFrameCallback(this);
        }
    }

    void setFullscreen(boolean on) {
        fullscreen = on;
        updateBars();
    }

    /** Keeps the screen on, as long as this can be seen. */
    void keepAwake(boolean on) {
        view.setKeepScreenOn(on);
    }

    void askLocation(boolean exact, String reason) {
        if (position == null) {
            position = new Position(this);
        }
        position.ask(exact, reason);
    }

    /** Measures, or doesn't any more. */
    void locate(boolean on, boolean exact) {
        if (position != null && on) {
            position.start(exact);
        } else if (position != null) {
            position.stop();
        }
    }

    /** Follows what the person has set for touches, and needs no permission. The number is that of a case of {@code Tap}. */
    void tap(int number) {
        boolean isNew = Build.VERSION.SDK_INT >= 30;
        int[] kinds = {
            HapticFeedbackConstants.CLOCK_TICK,
            HapticFeedbackConstants.CONTEXT_CLICK,
            isNew ? HapticFeedbackConstants.CONFIRM : HapticFeedbackConstants.CONTEXT_CLICK,
            HapticFeedbackConstants.LONG_PRESS,
            isNew ? HapticFeedbackConstants.REJECT : HapticFeedbackConstants.LONG_PRESS,
        };
        view.performHapticFeedback(kinds[number]);
    }

    void setTransparent() {
        view.setZOrderOnTop(true);
        view.getHolder().setFormat(PixelFormat.RGBA_8888);
    }

    void setPointer(int type) {
        view.setPointer(type);
    }

    /** The field with the focus: a new one, or one of another kind. */
    void startField(int inputType, int imeOptions) {
        view.startField(inputType, imeOptions);
    }

    void stopField() {
        wantsKeyboard = false;
        view.stopField();
    }

    /** The system ignores this while the window doesn't have the focus, as when a program starts with a field, so it is done later then. */
    void showKeyboard() {
        wantsKeyboard = !view.hasWindowFocus();
        if (!wantsKeyboard) {
            keyboard().showSoftInput(view, 0);
        }
    }

    /** The program moved the caret. With {@code restart} the text isn't what the input method knows. */
    void updateField(boolean restart, float x, float y, float height) {
        view.updateField(restart, x, y, height);
    }

    InputMethodManager keyboard() {
        return (InputMethodManager) getSystemService(Context.INPUT_METHOD_SERVICE);
    }

    void copy(String text) {
        ClipboardManager board = (ClipboardManager) getSystemService(Context.CLIPBOARD_SERVICE);
        board.setPrimaryClip(ClipData.newPlainText("", text));
    }

    void paste(int request) {
        ClipboardManager board = (ClipboardManager) getSystemService(Context.CLIPBOARD_SERVICE);
        ClipData data = board.getPrimaryClip();
        String text = null;
        if (data != null && data.getItemCount() > 0) {
            text = data.getItemAt(0).coerceToText(this).toString();
        }
        clipboard(request, text);
    }

    /** The clipboard for more than text. */
    Class<?> board() {
        // Android 7 can only make this on the main thread. Other threads get the same one afterwards.
        getSystemService(Context.CLIPBOARD_SERVICE);
        return Clipboard.class;
    }

    boolean open(String address) {
        try {
            startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(address)));
            return true;
        } catch (ActivityNotFoundException e) {
            return false;
        }
    }

    boolean choose(int request, boolean save, boolean many, String[] extensions, String name) {
        return files.choose(request, save, many, extensions, name);
    }

    void showNotification(int number, String title, String text, String[] actions, String place) {
        if (notes == null) {
            notes = new Notes(this);
        }
        notes.show(number, title, text, actions, place);
    }

    void planNotification(int number, String name, long time, String title, String text, String place) {
        if (notes == null) {
            notes = new Notes(this);
        }
        notes.plan(number, name, time, title, text, place);
    }

    void withdrawPlanned(String name) {
        if (notes == null) {
            notes = new Notes(this);
        }
        notes.withdrawPlanned(name);
    }

    void withdrawNotification(int number) {
        if (notes != null) {
            notes.withdraw(number);
        }
    }

    Files files() {
        return files;
    }
}
