package org.mosaic.probe.test;

import android.accessibilityservice.AccessibilityService;
import android.accessibilityservice.AccessibilityServiceInfo;
import android.app.Instrumentation;
import android.app.UiAutomation;
import android.content.ClipData;
import android.content.ClipDescription;
import android.content.ClipboardManager;
import android.content.ContentResolver;
import android.content.Context;
import android.content.Intent;
import android.database.Cursor;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Point;
import android.graphics.Rect;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.ParcelFileDescriptor;
import android.os.SystemClock;
import android.provider.OpenableColumns;
import android.util.DisplayMetrics;
import android.util.Log;
import android.view.Display;
import android.view.InputDevice;
import android.view.InputEvent;
import android.view.KeyCharacterMap;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.WindowManager;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityWindowInfo;
import java.io.ByteArrayOutputStream;
import java.io.FileNotFoundException;
import java.io.IOException;
import java.io.InputStream;
import java.lang.reflect.InvocationTargetException;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/**
 * Plays the user of the probe, reads what the probe writes to the log, and compares what is on the screen with what it should have drawn, pixel by pixel.
 *
 * <p>{@code android.sh} builds and runs it. It is a program of its own, with the rights that the system gives to tests.
 */
public final class Tests extends Instrumentation {
    private static final String[] TESTS = {
        "pictures", "waiting", "animation", "fingers", "pen", "mouse", "keys", "keyboard", "turning", "sizes", "appearance", "textSize", "background",
        "goingBack", "killed", "addresses", "accessibility", "exploring", "dialogs", "notifications", "later", "awake", "clipboard",
    };
    private static final String PROBE = "org.mosaic.probe";
    private static final String ACTIVITY = PROBE + "/dev.mosaic.MosaicActivity";
    private static final long PATIENCE = 20_000;

    private UiAutomation ui;
    /** Only lines after this one belong to the test. */
    private String mark = "";
    /** So many lines have been seen. */
    private int read;
    /** Pictures so far. */
    private int pictures;
    private String test;

    private static final class Skipped extends RuntimeException {
        Skipped(String why) {
            super(why);
        }
    }

    private interface Condition {
        boolean holds() throws Exception;
    }

    // Running.

    @Override
    public void onCreate(Bundle arguments) {
        super.onCreate(arguments);
        start();
    }

    @Override
    public void onStart() {
        super.onStart();
        ui = getUiAutomation();
        AccessibilityServiceInfo info = ui.getServiceInfo();
        info.flags |= AccessibilityServiceInfo.FLAG_RETRIEVE_INTERACTIVE_WINDOWS;
        ui.setServiceInfo(info);
        int failed = 0;
        for (String name : TESTS) {
            test = name;
            String result = "ok";
            long start = SystemClock.uptimeMillis();
            try {
                getClass().getDeclaredMethod(name).invoke(this);
            } catch (InvocationTargetException e) {
                Throwable cause = e.getCause();
                if (cause instanceof Skipped) {
                    result = "skipped: " + cause.getMessage();
                } else {
                    failed++;
                    result = "FAILED\n" + Log.getStackTraceString(cause) + "the probe has said:\n" + tail();
                    picture("failed");
                    try {
                        letGo.run();
                    } catch (AssertionError e2) {
                        result += "and " + e2.getMessage();
                    }
                }
            } catch (ReflectiveOperationException e) {
                failed++;
                result = "FAILED: " + e;
            }
            say("test " + name + " ... " + result + " (" + (SystemClock.uptimeMillis() - start) / 1000.0 + " s)");
        }
        shell("am force-stop " + PROBE);
        Bundle end = new Bundle();
        end.putString(REPORT_KEY_STREAMRESULT, failed == 0 ? "\nall tests passed\n" : "\n" + failed + " tests failed\n");
        finish(0, end);
    }

    private void say(String text) {
        Bundle line = new Bundle();
        line.putString(REPORT_KEY_STREAMRESULT, text + "\n");
        sendStatus(0, line);
    }

    private static void check(boolean holds, String what) {
        if (!holds) {
            throw new AssertionError(what);
        }
    }

    private void until(String what, Condition condition) throws Exception {
        long end = SystemClock.uptimeMillis() + PATIENCE;
        while (!condition.holds()) {
            check(SystemClock.uptimeMillis() < end, "never happened: " + what);
            SystemClock.sleep(100);
        }
    }

    /** Runs a command as the user of `adb shell`. There is no shell in between that knows about quotes. */
    private String shell(String command) {
        try (ParcelFileDescriptor result = ui.executeShellCommand(command);
                InputStream in = new ParcelFileDescriptor.AutoCloseInputStream(result)) {
            ByteArrayOutputStream out = new ByteArrayOutputStream();
            byte[] part = new byte[65536];
            for (int n = in.read(part); n > 0; n = in.read(part)) {
                out.write(part, 0, n);
            }
            return out.toString("UTF-8");
        } catch (IOException e) {
            throw new AssertionError(command, e);
        }
    }

    /** Keeps a picture for people to look at. */
    private void picture(String name) {
        shell("screencap -p /data/local/tmp/mosaic/" + String.format("%02d", ++pictures) + "-" + test + "-" + name + ".png");
    }

    // The probe.

    /** Starts it anew with these variables. */
    private void probe(String variables) throws Exception {
        shell("am force-stop " + PROBE);
        ui.setRotation(UiAutomation.ROTATION_FREEZE_0);
        shell("setprop debug.mosaic.probe " + (variables.isEmpty() ? "none" : variables));
        mark = "=== " + test + " " + SystemClock.uptimeMillis();
        Log.i("Probe", mark);
        read = 0;
        until("the mark", () -> !lines().isEmpty() || shell("logcat -d -v raw -s Probe:I").contains(mark));
        front();
        waitFor("frame 1 ");
        if (find(3_000, "Focus(true)") == null) {
            // The system asks what to do about another program that is slow, usually its launcher.
            tapOnFirst("Wait");
            waitFor("Focus(true)");
        }
    }

    /** Brings it back. */
    private void front() {
        shell("am start -W -n " + ACTIVITY);
    }

    /** What it has said since it was started. */
    private List<String> lines() {
        List<String> lines = new ArrayList<>();
        boolean mine = false;
        for (String line : shell("logcat -d -v raw -s Probe:I").split("\n")) {
            if (line.equals(mark)) {
                mine = true;
            } else if (mine && !line.startsWith("---------")) {
                lines.add(line);
            }
        }
        return lines;
    }

    private String tail() {
        List<String> lines = lines();
        StringBuilder text = new StringBuilder();
        for (String line : lines.subList(Math.max(0, lines.size() - 40), lines.size())) {
            text.append(line).append('\n');
        }
        return text.toString();
    }

    private void forget() {
        read = lines().size();
    }

    /** The next line with all of this in it, or null. */
    private String find(long patience, String... parts) {
        long end = SystemClock.uptimeMillis() + patience;
        while (true) {
            List<String> lines = lines();
            for (int i = read; i < lines.size(); i++) {
                boolean all = true;
                for (String part : parts) {
                    all &= lines.get(i).contains(part);
                }
                if (all) {
                    read = i + 1;
                    return lines.get(i);
                }
            }
            if (SystemClock.uptimeMillis() > end) {
                return null;
            }
            SystemClock.sleep(100);
        }
    }

    private String waitFor(String... parts) {
        String line = find(PATIENCE, parts);
        check(line != null, "no line with " + String.join(", ", parts) + " after line " + read);
        return line;
    }

    /** The number behind this name in a line. */
    private static float number(String line, String name) {
        Matcher m = Pattern.compile("\\b" + name + "[:=] ?(-?[0-9.]+)").matcher(line);
        check(m.find(), "no " + name + " in " + line);
        return Float.parseFloat(m.group(1));
    }

    private static void near(String line, String name, float wanted, float distance) {
        float is = number(line, name);
        check(Math.abs(is - wanted) <= distance, name + " is " + is + " instead of " + wanted + ": " + line);
    }

    /** The last line that starts like this. */
    private String last(String start) {
        String last = "";
        for (String line : lines()) {
            if (line.startsWith(start)) {
                last = line;
            }
        }
        return last;
    }

    /** The last thing it said about its size. */
    private String metrics() {
        String last = null;
        for (String line : lines()) {
            if (line.contains("Metrics {")) {
                last = line;
            }
        }
        return last;
    }

    // The screen.

    @SuppressWarnings("deprecation")
    private Point screen() {
        Display display = ((WindowManager) getContext().getSystemService(Context.WINDOW_SERVICE)).getDefaultDisplay();
        Point size = new Point();
        display.getRealSize(size);
        return size;
    }

    @SuppressWarnings("deprecation")
    private float density() {
        DisplayMetrics metrics = new DisplayMetrics();
        ((WindowManager) getContext().getSystemService(Context.WINDOW_SERVICE)).getDefaultDisplay().getRealMetrics(metrics);
        return metrics.density;
    }

    /** Waits until the picture is there, everywhere but under the bars, the keyboard, and what the finger left. */
    private void shows(String what) throws Exception {
        String[] difference = {""};
        long end = SystemClock.uptimeMillis() + PATIENCE;
        do {
            difference[0] = difference();
            if (difference[0] == null) {
                return;
            }
            SystemClock.sleep(200);
        } while (SystemClock.uptimeMillis() < end);
        throw new AssertionError(what + ": " + difference[0]);
    }

    /** The graphics of the emulator with Android 7 mix up to a sixteenth of a neighbor into each pixel. With Android 15 every pixel is right. */
    private static boolean far(int is, int wanted) {
        int most = Build.VERSION.SDK_INT < 26 ? (200 - 120) / 16 : 0;
        for (int shift = 0; shift < 32; shift += 8) {
            if (Math.abs((is >> shift & 0xff) - (wanted >> shift & 0xff)) > most) {
                return true;
            }
        }
        return false;
    }

    private String difference() {
        String metrics = metrics();
        float scale = number(metrics, "scale");
        String size = metrics.substring(metrics.indexOf('}'));
        int width = (int) number(size, "width");
        int height = (int) number(size, "height");
        Point screen = screen();
        if (screen.x != width || screen.y != height) {
            return "the probe has " + width + "x" + height + ", the screen " + screen.x + "x" + screen.y;
        }
        int left = Math.round(number(metrics, "left") * scale);
        int top = Math.round(number(metrics, "top") * scale);
        int right = width - Math.round(number(metrics, "right") * scale);
        int bottom = height - Math.round(Math.max(number(metrics, "bottom"), number(metrics, "keyboard")) * scale);
        Bitmap shot = ui.takeScreenshot();
        if (shot == null) {
            return "no picture";
        }
        Bitmap plain = shot.copy(Bitmap.Config.ARGB_8888, false);
        if (plain.getWidth() != width || plain.getHeight() != height) {
            return "the picture has " + plain.getWidth() + "x" + plain.getHeight();
        }
        int[] pixels = new int[width * height];
        plain.getPixels(pixels, 0, width, 0, 0, width, height);
        int wrong = 0;
        String first = null;
        for (int y = top; y < bottom; y++) {
            for (int x = left; x < right; x++) {
                int blue = ((x / 16 + y / 16) & 1) == 0 ? 200 : 120;
                int wanted = 0xff000000 | (x * 255 / width) << 16 | (y * 255 / height) << 8 | blue;
                if (far(pixels[y * width + x], wanted)) {
                    if (first == null) {
                        first = String.format("%08x instead of %08x at %d, %d", pixels[y * width + x], wanted, x, y);
                    }
                    wrong++;
                }
            }
        }
        return first == null ? null : first + ", " + wrong + " wrong pixels in " + left + ", " + top + ", " + right + ", " + bottom;
    }

    // The user.

    private void inject(InputEvent event) {
        check(ui.injectInputEvent(event, true), "the system doesn't take " + event);
    }

    private long down;
    /** Ends what a test that failed began with a finger or a pen, because the system refuses all others until then. */
    private Runnable letGo = () -> {};

    /** Each pointer: x, y, pressure, tilt, orientation. */
    private void motion(int action, int source, int tool, int buttons, int meta, float[]... pointers) {
        long now = SystemClock.uptimeMillis();
        if (action == MotionEvent.ACTION_DOWN) {
            down = now;
        }
        boolean hovers = action == MotionEvent.ACTION_HOVER_ENTER || action == MotionEvent.ACTION_HOVER_MOVE;
        boolean ends = action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_CANCEL || action == MotionEvent.ACTION_HOVER_EXIT;
        int end = hovers ? MotionEvent.ACTION_HOVER_EXIT : MotionEvent.ACTION_CANCEL;
        letGo = ends ? () -> {} : () -> motion(end, source, tool, 0, 0, pointers);
        MotionEvent.PointerProperties[] properties = new MotionEvent.PointerProperties[pointers.length];
        MotionEvent.PointerCoords[] places = new MotionEvent.PointerCoords[pointers.length];
        for (int i = 0; i < pointers.length; i++) {
            properties[i] = new MotionEvent.PointerProperties();
            properties[i].id = i;
            properties[i].toolType = tool;
            places[i] = new MotionEvent.PointerCoords();
            places[i].x = pointers[i][0];
            places[i].y = pointers[i][1];
            places[i].size = 1;
            places[i].pressure = pointers[i].length > 2 ? pointers[i][2] : 1;
            if (pointers[i].length > 3) {
                places[i].setAxisValue(MotionEvent.AXIS_TILT, pointers[i][3]);
                places[i].orientation = pointers[i][4];
            }
        }
        inject(MotionEvent.obtain(
                down, now, action, pointers.length, properties, places, meta, buttons, 1, 1, 0, 0, source, 0));
    }

    private void finger(int action, float[]... pointers) {
        motion(action, InputDevice.SOURCE_TOUCHSCREEN, MotionEvent.TOOL_TYPE_FINGER, 0, 0, pointers);
    }

    private void tap(float x, float y) {
        finger(MotionEvent.ACTION_DOWN, new float[] {x, y});
        SystemClock.sleep(50);
        finger(MotionEvent.ACTION_UP, new float[] {x, y});
    }

    private void key(int code, int meta) {
        long now = SystemClock.uptimeMillis();
        for (int action : new int[] {KeyEvent.ACTION_DOWN, KeyEvent.ACTION_UP}) {
            inject(new KeyEvent(
                    now, SystemClock.uptimeMillis(), action, code, 0, meta, KeyCharacterMap.VIRTUAL_KEYBOARD, 0, 0, InputDevice.SOURCE_KEYBOARD));
        }
    }

    private static final int CONTROL = KeyEvent.META_CTRL_ON | KeyEvent.META_CTRL_LEFT_ON;

    // What is written on the screen.

    private AccessibilityNodeInfo node(AccessibilityNodeInfo from, String name) {
        if (from == null) {
            return null;
        }
        if (name.equalsIgnoreCase(String.valueOf(from.getText())) || name.equalsIgnoreCase(String.valueOf(from.getContentDescription()))) {
            return from;
        }
        for (int i = 0; i < from.getChildCount(); i++) {
            AccessibilityNodeInfo found = node(from.getChild(i), name);
            if (found != null) {
                return found;
            }
        }
        return null;
    }

    /** Something with this name in any window. */
    private AccessibilityNodeInfo anywhere(String name) {
        for (AccessibilityWindowInfo window : ui.getWindows()) {
            AccessibilityNodeInfo found = node(window.getRoot(), name);
            if (found != null) {
                return found;
            }
        }
        return null;
    }

    private AccessibilityWindowInfo keyboardWindow() {
        for (AccessibilityWindowInfo window : ui.getWindows()) {
            if (window.getType() == AccessibilityWindowInfo.TYPE_INPUT_METHOD) {
                return window;
            }
        }
        return null;
    }

    private static Rect place(AccessibilityNodeInfo node) {
        Rect place = new Rect();
        node.getBoundsInScreen(place);
        return place;
    }

    private void tapOn(String name) throws Exception {
        AccessibilityNodeInfo[] found = {null};
        until(name + " is on the screen", () -> (found[0] = anywhere(name)) != null);
        Rect place = place(found[0]);
        tap(place.exactCenterX(), place.exactCenterY());
    }

    /** One tap on the first of these that is there, and time for what comes of it. Taps may get lost while things move. */
    private void tapOnFirst(String... names) throws Exception {
        for (String name : names) {
            AccessibilityNodeInfo found = anywhere(name);
            if (found != null) {
                Rect place = place(found);
                tap(place.exactCenterX(), place.exactCenterY());
                break;
            }
        }
        SystemClock.sleep(1500);
    }

    private static void describe(AccessibilityNodeInfo node, String indent, StringBuilder text) {
        if (node == null) {
            return;
        }
        text.append(indent).append(node.getClassName()).append(" '").append(node.getText()).append("' '")
                .append(node.getContentDescription()).append("' ").append(place(node).toShortString()).append('\n');
        for (int i = 0; i < node.getChildCount(); i++) {
            describe(node.getChild(i), indent + "  ", text);
        }
    }

    // The tests.

    private void pictures() throws Exception {
        probe("");
        String metrics = metrics();
        near(metrics, "scale", density(), 0.001f);
        // At least as high as the bar has always been. It is higher where a camera is in it.
        check(number(metrics, "top") >= 24, metrics);
        // The bar for going back is there, and isn't the keyboard.
        check(number(metrics, "bottom") >= 24 && number(metrics, "keyboard") == 0, metrics);
        // The system lets it appear slowly.
        SystemClock.sleep(1000);
        picture("start");
        shows("the first picture");
    }

    private long ticks(String pid) {
        // The name may have spaces, but it is in parentheses.
        String stat = shell("cat /proc/" + pid + "/stat");
        String[] parts = stat.substring(stat.lastIndexOf(')') + 2).split(" ");
        return Long.parseLong(parts[11]) + Long.parseLong(parts[12]);
    }

    private void waiting() throws Exception {
        probe("");
        SystemClock.sleep(5000);
        String pid = shell("pidof " + PROBE).trim();
        forget();
        long before = ticks(pid);
        // Nothing here may touch the probe.
        SystemClock.sleep(5000);
        long used = (ticks(pid) - before) * 10;
        say("waiting for 5 seconds: " + used + " ms of work");
        check(used <= 20, used + " ms of work without a reason");
        check(find(0, "") == null, "it did something: " + tail());
    }

    /** Frames per second. */
    private float rate() throws Exception {
        probe("PROBE_ANIMATE=1;PROBE_LOG_FRAMES=1");
        SystemClock.sleep(4000);
        List<Float> times = new ArrayList<>();
        String last = "";
        for (String line : lines()) {
            if (line.startsWith("frame 1 ")) {
                times.add(number(line, "time"));
                last = line;
            }
        }
        // The first ones are slow, because the system animates the start.
        times = times.subList(times.size() / 2, times.size());
        for (int i = 1; i < times.size(); i++) {
            check(times.get(i) > times.get(i - 1), "time goes back: " + times);
        }
        check(!last.contains("age=0"), last);
        return (times.size() - 1) / (times.get(times.size() - 1) - times.get(0)) * 1000;
    }

    @SuppressWarnings("deprecation")
    private float display() {
        return ((WindowManager) getContext().getSystemService(Context.WINDOW_SERVICE)).getDefaultDisplay().getRefreshRate();
    }

    private void animation() throws Exception {
        float display = display();
        float is = rate();
        say(is + " frames per second on a display with " + display);
        check(is > 10 && is < display * 1.05f, "not at the rhythm of the display");
        // The emulator puts pictures together without a GPU, so large ones take it longer than one period.
        try {
            shell("wm size 360x640");
            shell("wm density 160");
            SystemClock.sleep(1000);
            is = rate();
            say(is + " when it is small");
            check(is > 10 && is < display * 1.05f, "not at the rhythm of the display");
            if (Build.VERSION.SDK_INT >= 30) {
                // What the user sets for smooth pictures. Programs get 60 otherwise, also when the display can do more.
                shell("settings put system peak_refresh_rate 120.0");
                shell("settings put system min_refresh_rate 120.0");
                SystemClock.sleep(1000);
                display = display();
                is = rate();
                say(is + " frames per second on a display with " + display);
                check(is > 10 && is < display * 1.05f, "not at the rhythm of the display");
            }
        } finally {
            shell("settings delete system peak_refresh_rate");
            shell("settings delete system min_refresh_rate");
            shell("wm size reset");
            shell("wm density reset");
        }
    }

    private void fingers() throws Exception {
        probe("");
        float scale = density();
        finger(MotionEvent.ACTION_DOWN, new float[] {300, 900});
        String line = waitFor("Pointer", "kind: Touch", "phase: Down");
        near(line, "x", 300 / scale, 0.01f);
        near(line, "y", 900 / scale, 0.01f);
        // A mouse has the number 0.
        near(line, "id", 1, 0);
        picture("pressed");
        // A second one.
        int second = MotionEvent.ACTION_POINTER_DOWN | 1 << MotionEvent.ACTION_POINTER_INDEX_SHIFT;
        finger(second, new float[] {300, 900}, new float[] {600, 1200});
        line = waitFor("Pointer", "phase: Down", "id: 2");
        near(line, "x", 600 / scale, 0.01f);
        for (int i = 1; i <= 10; i++) {
            finger(MotionEvent.ACTION_MOVE, new float[] {300 - 5 * i, 900 - 5 * i}, new float[] {600 + 5 * i, 1200 + 5 * i});
            SystemClock.sleep(16);
        }
        waitFor("Pointer", "phase: Move", "id: 2", "x: " + 650 / scale);
        second = MotionEvent.ACTION_POINTER_UP | 1 << MotionEvent.ACTION_POINTER_INDEX_SHIFT;
        finger(second, new float[] {250, 850}, new float[] {650, 1250});
        waitFor("Pointer", "phase: Up", "id: 2");
        finger(MotionEvent.ACTION_UP, new float[] {250, 850});
        waitFor("Pointer", "phase: Up", "id: 1");
        // The system takes it away, for a gesture of its own.
        finger(MotionEvent.ACTION_DOWN, new float[] {300, 900});
        finger(MotionEvent.ACTION_CANCEL, new float[] {300, 900});
        waitFor("Pointer", "phase: Cancel");
    }

    private void pen() throws Exception {
        probe("");
        int source = InputDevice.SOURCE_TOUCHSCREEN | InputDevice.SOURCE_STYLUS;
        // Leans to the right by 30 degrees.
        float[] place = {400, 800, 0.25f, (float) Math.PI / 6, (float) Math.PI / 2};
        motion(MotionEvent.ACTION_HOVER_ENTER, source, MotionEvent.TOOL_TYPE_STYLUS, 0, 0, place);
        motion(MotionEvent.ACTION_HOVER_MOVE, source, MotionEvent.TOOL_TYPE_STYLUS, 0, 0, place);
        waitFor("Pointer", "kind: Pen", "phase: Move");
        motion(MotionEvent.ACTION_HOVER_EXIT, source, MotionEvent.TOOL_TYPE_STYLUS, 0, 0, place);
        motion(MotionEvent.ACTION_DOWN, source, MotionEvent.TOOL_TYPE_STYLUS, 0, 0, place);
        String line = waitFor("Pointer", "kind: Pen", "phase: Down");
        near(line, "pressure", 0.25f, 0.001f);
        say(line);
        motion(MotionEvent.ACTION_UP, source, MotionEvent.TOOL_TYPE_STYLUS, 0, 0, place);
        waitFor("Pointer", "kind: Pen", "phase: Up");
        motion(MotionEvent.ACTION_DOWN, source, MotionEvent.TOOL_TYPE_ERASER, 0, 0, place);
        waitFor("Pointer", "kind: Pen", "phase: Down", "eraser: true");
        motion(MotionEvent.ACTION_UP, source, MotionEvent.TOOL_TYPE_ERASER, 0, 0, place);
    }

    private void mouse() throws Exception {
        probe("");
        float scale = density();
        // One that doesn't say which button.
        shell("input mouse tap 500 700");
        String line = waitFor("Pointer", "kind: Mouse", "phase: Down");
        near(line, "x", 500 / scale, 0.01f);
        check(line.contains("Some(Primary)"), line);
        waitFor("Pointer", "kind: Mouse", "phase: Up", "Some(Primary)");
        float[] place = {520, 720};
        motion(MotionEvent.ACTION_HOVER_ENTER, InputDevice.SOURCE_MOUSE, MotionEvent.TOOL_TYPE_MOUSE, 0, 0, place);
        motion(MotionEvent.ACTION_HOVER_MOVE, InputDevice.SOURCE_MOUSE, MotionEvent.TOOL_TYPE_MOUSE, 0, 0, place);
        line = waitFor("Pointer", "kind: Mouse", "phase: Move");
        near(line, "x", 520 / scale, 0.01f);
        // Android 16 refuses each event that doesn't go with those before, and for it all events of tests come from one device. Without this, no other pointer
        // could begin to hover any more.
        motion(MotionEvent.ACTION_HOVER_EXIT, InputDevice.SOURCE_MOUSE, MotionEvent.TOOL_TYPE_MOUSE, 0, 0, place);
    }

    private void keys() throws Exception {
        probe("PROBE_TEXT=1");
        key(KeyEvent.KEYCODE_H, 0);
        waitFor("text \"h\"");
        key(KeyEvent.KEYCODE_I, KeyEvent.META_SHIFT_ON | KeyEvent.META_SHIFT_LEFT_ON);
        waitFor("text \"hI\"");
        key(KeyEvent.KEYCODE_DEL, 0);
        waitFor("text \"h\"");
        key(KeyEvent.KEYCODE_DPAD_LEFT, 0);
        waitFor("Key", "named: Left");
        // The clipboard goes both ways.
        key(KeyEvent.KEYCODE_C, CONTROL);
        waitFor("Key", "character: \"c\"", "shortcut: true");
        key(KeyEvent.KEYCODE_V, CONTROL);
        waitFor("notice Clipboard", "Some(\"copied h\")");
    }

    private void keyboard() throws Exception {
        // Also while the system thinks that there is a real one.
        shell("settings put secure show_ime_with_hard_keyboard 1");
        probe("PROBE_TEXT=1");
        float shown = number(waitFor("Resized", "keyboard: "), "keyboard");
        until("the keyboard is there", () -> number(metrics(), "keyboard") > 100);
        SystemClock.sleep(1500);
        picture("shown");
        StringBuilder windows = new StringBuilder();
        AccessibilityWindowInfo keyboard = keyboardWindow();
        check(keyboard != null, "no keyboard among the windows");
        describe(keyboard.getRoot(), "", windows);
        Log.i("Tests", windows.toString());
        for (String letter : new String[] {"h", "e", "l", "l", "o"}) {
            tapOn(letter);
            SystemClock.sleep(300);
        }
        picture("typed");
        tapOn("Space");
        // Some compose the word, others don't.
        until("the text is there", () -> last("text ").equalsIgnoreCase("text \"hello \""));
        tapOn("Delete");
        // The keyboard may go on with the word, and then it isn't in the text for now.
        until("a letter is gone", () -> last("text ").equalsIgnoreCase("text \"hello\"")
                || last("text ").equals("text \"\"") && last("event 1 Ime").toLowerCase().contains("preedit { text: \"hello\""));
        // Going back only hides the keyboard.
        ui.performGlobalAction(AccessibilityService.GLOBAL_ACTION_BACK);
        until("the keyboard is gone", () -> number(metrics(), "keyboard") == 0);
        shows("without the keyboard");
        // Touching brings it back.
        tap(300, 900);
        until("the keyboard is back", () -> number(metrics(), "keyboard") > 100);
        say("the keyboard has " + shown);
    }

    private void turning() throws Exception {
        probe("");
        Point upright = screen();
        String pid = shell("pidof " + PROBE);
        ui.setRotation(UiAutomation.ROTATION_FREEZE_90);
        waitFor("Resized", "width: " + upright.y + ", height: " + upright.x);
        SystemClock.sleep(1000);
        picture("turned");
        shows("on its side");
        // From one side to the other, without a change of the size.
        ui.setRotation(UiAutomation.ROTATION_FREEZE_270);
        SystemClock.sleep(2000);
        shows("on the other side");
        ui.setRotation(UiAutomation.ROTATION_FREEZE_0);
        waitFor("Resized", "width: " + upright.x + ", height: " + upright.y);
        SystemClock.sleep(1000);
        shows("upright again");
        check(pid.equals(shell("pidof " + PROBE)), "it was started again");
        check(String.join("\n", lines()).split("start Appearance").length == 2, "the activity was started again");
    }

    /** What folding and larger letters do. */
    private void sizes() throws Exception {
        probe("");
        try {
            shell("wm density 320");
            waitFor("Resized", "scale: 2.0");
            SystemClock.sleep(1000);
            picture("denser");
            shows("with another scale");
            shell("wm size 900x1200");
            waitFor("Resized", "width: 900, height: 1200");
            SystemClock.sleep(1000);
            picture("folded");
        } finally {
            shell("wm size reset");
            shell("wm density reset");
        }
        SystemClock.sleep(2000);
        shows("as before");
        check(String.join("\n", lines()).split("start Appearance").length == 2, "the activity was started again");
    }

    private void appearance() throws Exception {
        if (Build.VERSION.SDK_INT < 29) {
            throw new Skipped("there is no dark appearance before Android 10");
        }
        probe("");
        check(lines().get(0).contains("dark: false"), lines().get(0));
        try {
            shell("cmd uimode night yes");
            waitFor("appearance", "dark: true");
            SystemClock.sleep(1000);
            picture("dark");
            shows("in the dark");
            shell("settings put global animator_duration_scale 0");
            ui.performGlobalAction(AccessibilityService.GLOBAL_ACTION_HOME);
            waitFor("notice Suspended");
            front();
            waitFor("appearance", "reduced_motion: true");
        } finally {
            shell("cmd uimode night no");
            shell("settings put global animator_duration_scale 1");
        }
        waitFor("appearance", "dark: false");
    }

    private void textSize() throws Exception {
        probe("");
        String start = lines().get(0);
        check(start.contains("text_scale: 1.0"), start);
        check(start.contains(Build.VERSION.SDK_INT < 31 ? "accent: None" : "accent: Some(["), start);
        try {
            shell("settings put system font_scale 1.3");
            waitFor("appearance", "text_scale: 1.3");
        } finally {
            shell("settings put system font_scale 1.0");
        }
        waitFor("appearance", "text_scale: 1.0");
    }

    private void background() throws Exception {
        probe("PROBE_ANIMATE=1;PROBE_LOG_FRAMES=1");
        ui.performGlobalAction(AccessibilityService.GLOBAL_ACTION_HOME);
        waitFor("notice Suspended");
        SystemClock.sleep(1000);
        forget();
        SystemClock.sleep(2000);
        check(find(0, "frame 1 ") == null, "it draws although nobody sees it");
        front();
        waitFor("notice Resumed");
        // The frame that it wanted when it went away.
        waitFor("frame 1 ");
        // Its pictures are compared when they don't move.
        shell("setprop debug.mosaic.probe none");
        waitFor("Focus(true)");
        SystemClock.sleep(1000);
        picture("back");
        shows("back again");
    }

    private void goingBack() throws Exception {
        probe("");
        ui.performGlobalAction(AccessibilityService.GLOBAL_ACTION_BACK);
        waitFor("Key", "named: Back");
        waitFor("end frames=");
        // The process may live on, and has to start the program again.
        SystemClock.sleep(1000);
        front();
        waitFor("start Appearance");
        waitFor("frame 1 ");
        waitFor("Focus(true)");
        shows("the second program");
    }

    private void killed() throws Exception {
        probe("");
        String pid = shell("pidof " + PROBE);
        ui.performGlobalAction(AccessibilityService.GLOBAL_ACTION_HOME);
        waitFor("notice Suspended");
        // The system does this when it needs the memory. At first the program still counts as one that is being used.
        try {
            until("the process is gone", () -> {
                shell("am kill --user 0 " + PROBE);
                return !pid.equals(shell("pidof " + PROBE));
            });
        } catch (AssertionError e) {
            say(shell("dumpsys activity processes " + PROBE));
            throw e;
        }
        front();
        waitFor("start Appearance");
        waitFor("frame 1 ");
        waitFor("Focus(true)");
        shows("the program that was killed");
    }

    private void addresses() throws Exception {
        probe("");
        shell("am start -W -n " + ACTIVITY + " -a android.intent.action.VIEW -d mosaic:hello?a=1");
        waitFor("notice Open", "mosaic:hello?a=1");
        shell("am send-trim-memory " + PROBE + " RUNNING_CRITICAL");
        waitFor("notice LowMemory");
    }

    private AccessibilityNodeInfo wanted(String name) throws Exception {
        AccessibilityNodeInfo[] found = {null};
        until(name + " is in the tree", () -> (found[0] = node(ui.getRootInActiveWindow(), name)) != null);
        return found[0];
    }

    private void accessibility() throws Exception {
        probe("");
        AccessibilityNodeInfo button = wanted("Press me");
        StringBuilder tree = new StringBuilder();
        describe(ui.getRootInActiveWindow(), "", tree);
        say(tree.toString());
        check("android.widget.Button".contentEquals(button.getClassName()), "it is a " + button.getClassName());
        int top = Math.round(number(metrics(), "top") * number(metrics(), "scale"));
        check(place(button).equals(new Rect(10, top + 10, 110, top + 40)), "it is at " + place(button));
        check(button.performAction(AccessibilityNodeInfo.ACTION_CLICK), "it can't be clicked");
        waitFor("Accessibility", "action: Click");
        AccessibilityNodeInfo box = wanted("Check me");
        check(box.isCheckable() && !box.isChecked(), "it is " + box);
        check(box.performAction(AccessibilityNodeInfo.ACTION_CLICK), "it can't be clicked");
        until("it is checked", () -> wanted("Check me").isChecked());
    }

    /** Somebody who can't see the screen moves a finger over it. */
    private void exploring() throws Exception {
        probe("");
        AccessibilityServiceInfo info = ui.getServiceInfo();
        int before = info.flags;
        try {
            info.flags |= AccessibilityServiceInfo.FLAG_REQUEST_TOUCH_EXPLORATION_MODE;
            ui.setServiceInfo(info);
            SystemClock.sleep(1000);
            // Not before, because the window may still have been opening then.
            Rect place = place(wanted("Check me"));
            say("it is at " + place);
            ui.executeAndWaitForEvent(
                    () -> {
                        // The system makes this of a finger. It doesn't do that with fingers of tests, so they start here.
                        int touch = InputDevice.SOURCE_TOUCHSCREEN;
                        int tool = MotionEvent.TOOL_TYPE_FINGER;
                        motion(MotionEvent.ACTION_HOVER_ENTER, touch, tool, 0, 0, new float[] {30, place.exactCenterY()});
                        motion(MotionEvent.ACTION_HOVER_MOVE, touch, tool, 0, 0, new float[] {35, place.exactCenterY()});
                        motion(MotionEvent.ACTION_HOVER_EXIT, touch, tool, 0, 0, new float[] {35, place.exactCenterY()});
                    },
                    event -> {
                        AccessibilityNodeInfo source = event.getSource();
                        Log.i("Tests", "event " + event);
                        return source != null && (event.getText() + " " + source.getText() + source.getContentDescription()).contains("Check me");
                    },
                    PATIENCE);
        } finally {
            info.flags = before;
            ui.setServiceInfo(info);
        }
    }

    private void dialogs() throws Exception {
        shell("screencap -p /sdcard/Download/mosaic.png");
        probe("");
        key(KeyEvent.KEYCODE_O, CONTROL);
        waitFor("dialog RequestId");
        waitFor("Focus(false)");
        SystemClock.sleep(4000);
        picture("open");
        ui.performGlobalAction(AccessibilityService.GLOBAL_ACTION_BACK);
        waitFor("notice Dialog", "[]");
        waitFor("Focus(true)");
        // Now with an answer.
        key(KeyEvent.KEYCODE_O, CONTROL);
        waitFor("dialog RequestId");
        waitFor("Focus(false)");
        // Some show the files that were used last, others nothing. Then the menu has their place. Only a list always has names.
        until("a file is chosen", () -> {
            tapOnFirst("mosaic.png", "List view", "Downloads", "Show roots");
            return last("notice Dialog").contains("mosaic.png");
        });
        waitFor("Focus(true)");
        key(KeyEvent.KEYCODE_S, CONTROL);
        waitFor("dialog RequestId");
        waitFor("Focus(false)");
        SystemClock.sleep(3000);
        picture("save");
        StringBuilder tree = new StringBuilder();
        describe(ui.getRootInActiveWindow(), "", tree);
        Log.i("Tests", tree.toString());
        until("it is saved", () -> {
            if (keyboardWindow() != null) {
                // It may cover the button.
                ui.performGlobalAction(AccessibilityService.GLOBAL_ACTION_BACK);
                SystemClock.sleep(1000);
            }
            AccessibilityNodeInfo recent = anywhere("Recent");
            if (recent != null && recent.isVisibleToUser()) {
                // Nothing can be saved there. The menu may stay open, until somebody taps next to it.
                tapOnFirst("Show roots");
                tapOnFirst("Downloads");
                tap(screen().x - 20, screen().y / 3f);
                SystemClock.sleep(1500);
            }
            tapOnFirst("Save");
            return last("notice Dialog").contains("probe.png");
        });
        waitFor("Focus(true)");
        shows("after the dialogs");
    }

    /** Tells the probe to do something. */
    private void tell(String line) {
        shell("am start -W -n " + ACTIVITY + " -a android.intent.action.VIEW -d mosaic:tell/" + line);
    }

    /** Pulls the list down until this is on the screen, or once. */
    private void openShade(String name, String text) {
        for (int i = 0; i < 5; i++) {
            ui.performGlobalAction(AccessibilityService.GLOBAL_ACTION_NOTIFICATIONS);
            SystemClock.sleep(1500);
            if (text == null || anywhere(text) != null) {
                break;
            }
        }
        picture(name);
    }

    private void notifications() throws Exception {
        shell("pm clear " + PROBE);
        probe("");
        // The second is gone before the user has answered. All in one address: another one would close the question.
        tell("notify+Hello%7C%3Cb%3Ebold%3C/b%3E%0Anotify+Early%7C%0Awithdraw+2");
        if (Build.VERSION.SDK_INT >= 33) {
            // Only now.
            until("the system asks", () -> anywhere("Allow") != null);
            picture("question");
            tapOn("Allow");
        }
        waitFor("notice Notification(RequestId(1), Shown)");
        openShade("shade", "Hello");
        check(anywhere("<b>bold</b>") != null, "the text is as it was given");
        check(anywhere("Early") == null, "one that was withdrawn is there");
        tapOn("Hello");
        waitFor("notice Notification(RequestId(1), Clicked)");
        waitFor("Focus(true)");
        String number = "3";
        tell("notify+Buttons%7Ctext%7CYes%7CNo");
        waitFor("notice Notification(RequestId(" + number + "), Shown)");
        tell("renotify+" + number + "+Others%7Ctext%7CLeft%7CRight");
        waitFor("notice Notification(RequestId(" + number + "), Shown)");
        openShade("buttons", "Right");
        check(anywhere("Buttons") == null, "the one that was replaced is there");
        tapOn("Right");
        waitFor("notice Notification(RequestId(" + number + "), Action(1))");
        waitFor("Focus(true)");
        // The same number, again.
        tell("renotify+" + number + "+Third%7Ctext");
        waitFor("notice Notification(RequestId(" + number + "), Shown)");
        boolean closed = false;
        // Android 7 sometimes shuts the list again while it opens, and then the finger is on the program.
        for (int i = 0; i < 4 && !closed; i++) {
            openShade("third", "Third");
            check(anywhere("Others") == null, "the one with the button is there");
            AccessibilityNodeInfo third = anywhere("Third");
            if (third == null) {
                continue;
            }
            Rect place = place(third);
            int y = place.centerY();
            shell("input swipe " + place.left + " " + y + " " + (screen().x - 10) + " " + y + " 300");
            SystemClock.sleep(1500);
            if (anywhere("Third") != null) {
                // Android 15 on a slow machine takes that for a touch.
                tapOnFirst("Clear all");
            }
            closed = find(2000, "notice Notification(RequestId(" + number + "), Closed)") != null;
        }
        check(closed, "the program hears that the user has closed it");
        // The list may have gone by itself, so the key for that could be for the program.
        shell("cmd statusbar collapse");
        tell("renotify+" + number + "+Gone%7Ctext");
        waitFor("notice Notification(RequestId(" + number + "), Shown)");
        tell("withdraw+" + number);
        openShade("withdrawn", null);
        check(anywhere("Gone") == null, "the one that was withdrawn is there");
        check(find(500, "notice Notification") == null, "nothing more comes for it");
        ui.performGlobalAction(AccessibilityService.GLOBAL_ACTION_BACK);
    }

    /** Those at a time, which the system shows also when the program has ended by then. */
    private void later() throws Exception {
        if (Build.VERSION.SDK_INT >= 33) {
            shell("pm grant " + PROBE + " android.permission.POST_NOTIFICATIONS");
        }
        probe("");
        shell("cmd statusbar collapse");
        tell("plan+soon+3000+Soon%7Ctext%0Aplan+never+4000+Never%7Ctext%0Aunplan+never");
        waitFor("notice Notification(RequestId(1), Planned)");
        waitFor("notice Notification(RequestId(2), Planned)");
        SystemClock.sleep(6000);
        openShade("planned", "Soon");
        check(anywhere("Soon") != null, "it is there when its time has come");
        check(anywhere("Never") == null, "one that was taken back is there");
        shell("cmd statusbar collapse");
        // Also after it has been shown.
        tell("unplan+soon%0Aplace+/chats/7%0Aplan+after+20000+After%7Ctext");
        waitFor("notice Notification(RequestId(3), Planned)");
        String pid = shell("pidof " + PROBE);
        ui.performGlobalAction(AccessibilityService.GLOBAL_ACTION_HOME);
        waitFor("notice Suspended");
        until("the process is gone", () -> {
            shell("am kill --user 0 " + PROBE);
            return !pid.equals(shell("pidof " + PROBE));
        });
        // Inexact alarms may be late by three quarters of the time.
        SystemClock.sleep(36_000);
        openShade("after", "After");
        check(anywhere("After") != null, "it comes although the program has ended");
        check(anywhere("Soon") == null, "the one that was taken away is there");
        tapOn("After");
        waitFor("start Appearance");
        waitFor("notice Place(\"/chats/7\")");
        // One that is shown at once, of a program that has ended meanwhile.
        tell("place+/chats/8%0Anotify+Eighth%7Ctext%7CYes");
        waitFor("notice Notification(RequestId(1), Shown)");
        String second = shell("pidof " + PROBE);
        ui.performGlobalAction(AccessibilityService.GLOBAL_ACTION_HOME);
        waitFor("notice Suspended");
        until("the process is gone again", () -> {
            shell("am kill --user 0 " + PROBE);
            return !second.equals(shell("pidof " + PROBE));
        });
        openShade("eighth", "Eighth");
        tapOn("Eighth");
        waitFor("start Appearance");
        waitFor("notice Place(\"/chats/8\")");
        // Another program can't send one.
        shell("am start -W -n " + ACTIVITY + " -a dev.mosaic.NOTIFICATION -d mosaic-notification:a/1/0 --es dev.mosaic.place /chats/9");
        check(find(2_000, "notice Place") == null, "a place from somebody else counts");
    }

    private void awake() throws Exception {
        probe("");
        check(!staysOn(), "nobody has asked yet");
        tell("awake+on");
        until("the screen stays on", this::staysOn);
        tell("awake+off");
        until("it may go dark again", () -> !staysOn());
    }

    /** Whether a window keeps the screen on. */
    private boolean staysOn() {
        for (String line : shell("dumpsys power").split("\n")) {
            if (line.trim().startsWith("SCREEN_BRIGHT_WAKE_LOCK")) {
                return true;
            }
        }
        return false;
    }

    // The clipboard in several forms.

    private interface Use<T> {
        T with(ClipboardManager board) throws Exception;
    }

    /** Does something in another program in front of the probe, and goes back to the probe. */
    private <T> T elsewhere(final Use<T> use) throws Exception {
        Intent start = new Intent(getContext(), Other.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TASK);
        final Other other = (Other) startActivitySync(start);
        until("the other program is in front", () -> {
            // New versions of Android say first that the tests are for an old one.
            if (!other.isFocused && anywhere("OK") != null) {
                tapOnFirst("OK");
            }
            return other.isFocused;
        });
        try {
            // Android 7 can only make it on the main thread.
            runOnMainSync(() -> other.getSystemService(Context.CLIPBOARD_SERVICE));
            return use.with((ClipboardManager) other.getSystemService(Context.CLIPBOARD_SERVICE));
        } finally {
            forget();
            other.finish();
            waitFor("Focus(true)");
        }
    }

    private static byte[] all(InputStream in) throws IOException {
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        byte[] buffer = new byte[1 << 16];
        for (int n = in.read(buffer); n > 0; n = in.read(buffer)) {
            out.write(buffer, 0, n);
        }
        in.close();
        return out.toByteArray();
    }

    /** What the probe says about these bytes. */
    private static String sum(byte[] bytes) {
        return "content " + bytes.length + " bytes, sum " + Integer.toUnsignedString(Arrays.hashCode(bytes));
    }

    private void clipboard() throws Exception {
        final ContentResolver resolver = getContext().getContentResolver();
        probe("");
        tell("offer+html=%3Cb%3Ebold%3C/b%3E%7Clater:500:png=64x48%7Ctext=plain%7Cfiles=/system/etc/hosts%7Capplication/x-own=one");
        waitFor("notice Open");
        final byte[] png = elsewhere(board -> {
            until("it is there", () -> board.hasPrimaryClip() && board.getPrimaryClipDescription().hasMimeType("application/x-own"));
            ClipDescription description = board.getPrimaryClipDescription();
            for (String type : new String[] {"text/html", "text/plain", "image/png", "text/uri-list"}) {
                check(description.hasMimeType(type), type + " in " + description);
            }
            ClipData data = board.getPrimaryClip();
            ClipData.Item first = data.getItemAt(0);
            check(first.getHtmlText().equals("<b>bold</b>") && first.getText().toString().equals("plain"), "text in " + data);
            check(last("makes").isEmpty(), "nobody has asked for the picture yet");
            check(Arrays.asList(resolver.getStreamTypes(first.getUri(), "image/*")).toString().equals("[image/png]"), "types");
            byte[] own = all(resolver.openTypedAssetFileDescriptor(first.getUri(), "application/x-own", null).createInputStream());
            check(new String(own).equals("one"), "the type of its own: " + new String(own));
            byte[] made = all(resolver.openTypedAssetFileDescriptor(first.getUri(), "image/*", null).createInputStream());
            Bitmap picture = BitmapFactory.decodeByteArray(made, 0, made.length);
            check(picture.getWidth() == 64 && picture.getHeight() == 48, "the picture");
            // As programs do that know nothing about types.
            check(Arrays.equals(all(resolver.openInputStream(first.getUri())), made), "the same without a type");
            Uri file = data.getItemAt(1).getUri();
            check(new String(all(resolver.openInputStream(file))).contains("localhost"), "the file");
            try (Cursor names = resolver.query(file, new String[] {OpenableColumns.DISPLAY_NAME}, null, null, null)) {
                check(names.moveToFirst() && names.getString(0).equals("hosts"), "the name of the file");
            }
            try {
                resolver.openOutputStream(file);
                check(false, "it can be written");
            } catch (FileNotFoundException | SecurityException e) {
                // As it should be.
            }
            return made;
        });
        check(last("makes").contains("makes png on another thread"), "it is made on a thread");
        // What it has copied itself.
        tell("forms");
        waitFor("ClipboardForms", "[Html, Png, Text, Files, Other(\"application/x-own\")]");
        tell("read+png");
        waitFor(sum(png));
        tell("read+files");
        waitFor("ClipboardContent", "Files([\"/system/etc/hosts\"])");

        // What others have copied.
        elsewhere(board -> {
            board.setPrimaryClip(ClipData.newHtmlText("", "small", "<i>small</i>"));
            return null;
        });
        tell("forms");
        waitFor("ClipboardForms", "[Html, Text]");
        tell("read+html");
        waitFor("ClipboardContent", "Html(\"<i>small</i>\")");
        tell("read+text");
        waitFor("ClipboardContent", "Text(\"small\")");
        tell("read+png");
        waitFor("ClipboardContent", "None");
        Things.png = png;
        if (Build.VERSION.SDK_INT < 26) {
            // As every program has to there that copies more than text.
            for (String name : new String[] {"a.png", "own", "nonsense.png", "endless.png", "silent.png"}) {
                getContext().grantUriPermission(PROBE, Things.address(name), Intent.FLAG_GRANT_READ_URI_PERMISSION);
            }
        }
        String[][] things = {
            // Old versions of Android say that there are addresses, too.
            {"a.png", "forms", "[Png"},
            {"a.png", "read+png", sum(png)},
            {"a.png", "read+files", "/a.png\"])"},
            {"own", "read+application/x-own", sum(new byte[] {7, 0, 9})},
            {"own", "read+image/jpeg", "None"},
            // Not what its name says, without an end, and never there.
            {"nonsense.png", "read+png", "None"},
            {"endless.png", "read+png", "None"},
            {"silent.png", "read+png", "None"},
        };
        String there = "";
        for (String[] thing : things) {
            if (!there.equals(thing[0])) {
                elsewhere(board -> {
                    board.setPrimaryClip(ClipData.newUri(resolver, "", Things.address(thing[0])));
                    return null;
                });
                there = thing[0];
            }
            tell(thing[1]);
            String content = thing[2].startsWith("content") ? "content " : "notice Clipboard";
            check(find(60_000, content, thing[2]) != null, thing[0] + ": " + thing[1]);
        }
        // Somebody wants to have a file of the probe itself. New versions of Android don't even let them ask.
        if (elsewhere(board -> {
            try {
                board.setPrimaryClip(ClipData.newRawUri("", Uri.parse("content://0@" + PROBE + ".clipboard/1/0/hosts")));
                return true;
            } catch (SecurityException e) {
                return false;
            }
        })) {
            tell("read+files");
            waitFor("ClipboardContent", "None");
        }
        tell("copy+alone");
        waitFor("notice Open");
        elsewhere(board -> {
            check(board.getPrimaryClip().getItemAt(0).getText().toString().equals("alone"), "text alone");
            return null;
        });
    }
}
