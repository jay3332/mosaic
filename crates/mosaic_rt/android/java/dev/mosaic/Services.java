package dev.mosaic;

import android.app.Activity;
import android.app.Application;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.os.Bundle;
import java.io.ByteArrayOutputStream;
import java.io.FileNotFoundException;
import java.io.IOException;
import java.io.InputStream;

/**
 * What every program needs from Android. Called by crates/mosaic_rt/src/services/android.rs. What only some need is in Devices, Messages, Voice and Web,
 * which aren't in the package of the others.
 */
final class Services implements Application.ActivityLifecycleCallbacks {
    /** The program. */
    static Application app;
    /** What the user sees of it, to ask for a permission or to open something. */
    private static volatile Activity activity;

    /** How often an activity came to the front. */
    static int resumed;

    private Services() {}

    /** Called once, before the program starts, on the main thread. */
    static void start() throws Exception {
        if (app == null) {
            app = (Application) Class.forName("android.app.ActivityThread").getMethod("currentApplication").invoke(null);
            app.registerActivityLifecycleCallbacks(new Services());
        }
    }

    /** What the user sees of the program, or null. */
    static Activity activity() {
        return activity;
    }

    /** A class that is only in the package of a program that uses it. */
    static Class<?> part(String name) throws ClassNotFoundException {
        String own = Services.class.getName();
        return Class.forName(own.substring(0, own.lastIndexOf('.') + 1) + name);
    }

    /** The folder for the files of the program, which other programs can't read. */
    static String files() {
        return app.getFilesDir().getPath();
    }

    /** A file that comes with the program, or null. */
    static byte[] asset(String name) throws IOException {
        try (InputStream in = app.getAssets().open(name)) {
            ByteArrayOutputStream out = new ByteArrayOutputStream();
            byte[] part = new byte[1 << 16];
            for (int read; (read = in.read(part)) > 0; ) {
                out.write(part, 0, read);
            }
            return out.toByteArray();
        } catch (FileNotFoundException none) {
            return null;
        }
    }

    static boolean may(String permission) {
        return app.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED;
    }

    /** Lets the user decide about a permission, and waits for that. Not for the main thread. */
    static boolean ask(String permission) throws InterruptedException {
        Activity current = activity;
        if (may(permission) || current == null) {
            return may(permission);
        }
        long end = System.nanoTime() + 300_000_000_000L;
        synchronized (Services.class) {
            int before = resumed;
            current.runOnUiThread(() -> current.requestPermissions(new String[] {permission}, 0x4d6f));
            // The question is in front of the activity, which comes back when it was answered.
            while (resumed == before && !may(permission) && System.nanoTime() < end) {
                Services.class.wait(1000);
            }
        }
        return may(permission);
    }

    /** Lets the user send this to someone. */
    static boolean share(String title, String text, String url) {
        Intent send = new Intent(Intent.ACTION_SEND).setType("text/plain");
        send.putExtra(Intent.EXTRA_TEXT, text.isEmpty() || url.isEmpty() ? text + url : text + "\n" + url);
        if (!title.isEmpty()) {
            send.putExtra(Intent.EXTRA_SUBJECT, title);
        }
        Intent choose = Intent.createChooser(send, null);
        Activity current = activity;
        if (current != null) {
            current.startActivity(choose);
        } else {
            app.startActivity(choose.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        }
        return true;
    }

    @Override
    public void onActivityCreated(Activity activity, Bundle saved) {}

    @Override
    public void onActivityStarted(Activity activity) {
        Services.activity = activity;
    }

    @Override
    public void onActivityResumed(Activity activity) {
        Services.activity = activity;
        synchronized (Services.class) {
            resumed++;
            Services.class.notifyAll();
        }
    }

    @Override
    public void onActivityPaused(Activity activity) {}

    @Override
    public void onActivityStopped(Activity activity) {}

    @Override
    public void onActivitySaveInstanceState(Activity activity, Bundle out) {}

    @Override
    public void onActivityDestroyed(Activity activity) {
        if (Services.activity == activity) {
            Services.activity = null;
        }
    }
}
