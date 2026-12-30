package mosaic.library;

import java.util.HashMap;
import java.util.Map;

/** In place of the one that has the main thread of Android. */
final class Loop {
    static final Map<Long, MosaicView> views = new HashMap<>();
    static int wakes;

    private Loop() {}

    static MosaicView find(long view) {
        return views.get(view);
    }

    static void woken() {
        wakes++;
    }

    static void asked(String what, String text) {
        System.out.println("asked " + what + " " + text);
    }

    static void fail(Throwable error) {
        System.out.println("failed " + error.getMessage());
    }

    static void stopped(String message) {
        System.out.println("stopped " + message);
    }
}
