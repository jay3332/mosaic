package mosaic.library;

import java.nio.ByteBuffer;

/**
 * The functions of the library, as `view.h` describes them. `java.h` in crates/mosaic_c/runtime/include/mosaic has the other side. All of them are for the
 * main thread. A view that is 0 can't be given to them.
 */
final class Native {
    static {
        System.loadLibrary("library");
    }

    private Native() {}

    /** An instance of the component with this number. */
    static native long make(int component);

    static native void free(int component, long view);

    /** Gives a property its value, or false if it can't have this one. */
    static native boolean set(long view, int property, Object value);

    /** Calls an exported function. */
    static native Object call(int function, Object[] values);

    static native double update();

    static native void appearance(boolean dark, boolean still, boolean rightToLeft);

    static native void language(String language);

    static native void clipboard(String text);

    static native void resize(long view, float width, float height, float scale);

    static native void pointer(long view, int action, float x, float y, int kind, int id, int button, int held);

    static native boolean scroll(long view, float x, float y, float right, float down, int held);

    static native boolean key(long view, String key);

    static native boolean type(long view, String text);

    static native boolean replace(long view, int from, int to, String text);

    static native boolean select(long view, int from, int to);

    static native void focus(long view, boolean hasFocus);

    static native void blur(long view);

    static native void visible(long view, boolean isVisible);

    static native String cursor(long view);

    /** The text field with the focus, or null: its text, its kind, an int[] of from, to and whether it has lines, and a float[] with the caret. */
    static native Object[] field(long view);

    static native void natural(long view, float[] size);

    /** Paints, and gives the pixels if they are others than before. They are there until the next call. */
    static native ByteBuffer frame(long view, int[] size);

    static native double nextFrame(long view);

    /** The tree for screen readers, if it is another one than before: see `Nodes`. */
    static native Object[] access(long view);

    static native boolean assist(long view, long item, int action, String text);

    // The library calls these. Nothing that they throw gets out of them.

    private static void heard(long view, int event, Object[] values) {
        try {
            MosaicView of = Loop.find(view);
            if (of != null) {
                of.hear(event, values);
            }
        } catch (Throwable error) {
            Loop.fail(error);
        }
    }

    private static void woken() {
        Loop.woken();
    }

    private static void asked(String what, String text) {
        try {
            Loop.asked(what, text);
        } catch (Throwable error) {
            Loop.fail(error);
        }
    }

    private static void stopped(String code, String message) {
        Loop.stopped(message);
    }
}
