package mosaic.library;

import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.content.Intent;
import android.content.res.Configuration;
import android.net.Uri;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.provider.Settings;
import android.view.HapticFeedbackConstants;
import android.view.View;
import java.lang.ref.WeakReference;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.Iterator;
import java.util.List;
import java.util.Locale;
import java.util.Map;

/** What all instances have together: they are one program with one clock. */
final class Loop {
    private static final Handler handler = new Handler(Looper.getMainLooper());
    private static final Runnable follow = Loop::follow;

    /** An instance whose view nobody has any more. */
    private static final class Shown {
        final WeakReference<MosaicView> view;
        final int component;

        Shown(MosaicView view, int component) {
            this.view = new WeakReference<>(view);
            this.component = component;
        }
    }

    private static final Map<Long, Shown> views = new HashMap<>();
    private static Context context;
    private static boolean isSoon;
    static MosaicView.OnAsk onAsk;

    private Loop() {}

    static void check() {
        if (Looper.myLooper() != Looper.getMainLooper()) {
            throw new IllegalStateException("a view of Mosaic can only be used on the main thread");
        }
    }

    static long make(MosaicView view, int component) {
        check();
        if (context == null) {
            context = view.getContext().getApplicationContext();
            Native.language(Locale.getDefault().toLanguageTag());
        }
        look(view.getContext());
        for (Iterator<Map.Entry<Long, Shown>> all = views.entrySet().iterator(); all.hasNext(); ) {
            Map.Entry<Long, Shown> one = all.next();
            if (one.getValue().view.get() == null) {
                all.remove();
                Native.free(one.getValue().component, one.getKey());
            }
        }
        long made = Native.make(component);
        views.put(made, new Shown(view, component));
        return made;
    }

    static void free(long view) {
        Shown shown = views.remove(view);
        if (shown != null) {
            Native.free(shown.component, view);
            soon();
        }
    }

    static MosaicView find(long view) {
        Shown shown = views.get(view);
        return shown == null ? null : shown.view.get();
    }

    /** Light or dark, movement, and the direction of writing, as the system or the activity has them. */
    static void look(Context context) {
        Configuration now = context.getResources().getConfiguration();
        boolean isDark = (now.uiMode & Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES;
        boolean isStill = Settings.Global.getFloat(context.getContentResolver(), Settings.Global.ANIMATOR_DURATION_SCALE, 1) == 0;
        Native.appearance(isDark, isStill, now.getLayoutDirection() == View.LAYOUT_DIRECTION_RTL);
    }

    /** Lets the library go on as soon as what runs now is over. Everything that is set until then happens at once. */
    static void soon() {
        if (!isSoon) {
            isSoon = true;
            handler.removeCallbacks(follow);
            handler.post(follow);
        }
    }

    /** From any thread. */
    static void woken() {
        handler.post(Loop::soon);
    }

    private static void follow() {
        isSoon = false;
        double wait = Native.update();
        List<MosaicView> all = new ArrayList<>();
        for (Shown shown : views.values()) {
            MosaicView view = shown.view.get();
            if (view != null) {
                all.add(view);
            }
        }
        for (MosaicView view : all) {
            view.follow();
        }
        if (!isSoon && wait < Integer.MAX_VALUE) {
            handler.postDelayed(follow, (long) Math.ceil(wait));
        }
    }

    /** Something of the program around the library went wrong in a call from the library. It is thrown where nothing of the library waits for it. */
    static void fail(Throwable error) {
        handler.post(() -> {
            if (error instanceof Error) {
                throw (Error) error;
            }
            // Kotlin doesn't have to declare the others.
            throw error instanceof RuntimeException ? (RuntimeException) error : new IllegalStateException(error);
        });
    }

    static void asked(String what, String text) {
        if (onAsk != null && onAsk.call(what, text)) {
            return;
        }
        switch (what) {
            case "open":
                open(new Intent(Intent.ACTION_VIEW, Uri.parse(text)));
                break;
            case "copy":
                clipboard().setPrimaryClip(ClipData.newPlainText("", text));
                break;
            case "tap":
                tap(text);
                break;
            case "share":
                Intent send = new Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text);
                open(Intent.createChooser(send, null));
                break;
            default:
                break;
        }
    }

    /** On one of the views that can be seen: Android wants one for it. */
    private static void tap(String what) {
        boolean isNew = Build.VERSION.SDK_INT >= 30;
        int kind;
        switch (what) {
            case "selection":
                kind = HapticFeedbackConstants.CLOCK_TICK;
                break;
            case "success":
                kind = isNew ? HapticFeedbackConstants.CONFIRM : HapticFeedbackConstants.CONTEXT_CLICK;
                break;
            case "warning":
                kind = HapticFeedbackConstants.LONG_PRESS;
                break;
            case "error":
                kind = isNew ? HapticFeedbackConstants.REJECT : HapticFeedbackConstants.LONG_PRESS;
                break;
            default:
                kind = HapticFeedbackConstants.CONTEXT_CLICK;
                break;
        }
        for (Shown shown : views.values()) {
            MosaicView view = shown.view.get();
            if (view != null && view.isShown()) {
                view.performHapticFeedback(kind);
                return;
            }
        }
    }

    private static void open(Intent intent) {
        try {
            context.startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        } catch (ActivityNotFoundException none) {
            // Nothing here can show it.
        }
    }

    private static ClipboardManager clipboard() {
        return (ClipboardManager) context.getSystemService(Context.CLIPBOARD_SERVICE);
    }

    /** Only when somebody pastes: the system tells people each time that a program reads it. */
    static void readClipboard() {
        ClipData data = clipboard().getPrimaryClip();
        boolean isThere = data != null && data.getItemCount() > 0;
        Native.clipboard(isThere ? data.getItemAt(0).coerceToText(context).toString() : "");
    }

    /** The process ends after this. What the program has for its own mistakes hears of it first, so it is in the same reports. */
    static void stopped(String message) {
        Thread thread = Thread.currentThread();
        Thread.UncaughtExceptionHandler hears = thread.getUncaughtExceptionHandler();
        if (hears != null) {
            hears.uncaughtException(thread, new IllegalStateException(message));
        }
    }
}
