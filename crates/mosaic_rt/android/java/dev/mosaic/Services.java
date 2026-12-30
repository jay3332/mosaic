package dev.mosaic;

import android.app.Activity;
import android.app.Application;
import android.app.Notification;
import android.app.NotificationManager;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.os.Build;
import android.os.Bundle;
import java.io.ByteArrayOutputStream;
import java.io.FileNotFoundException;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.ConnectException;
import java.net.HttpURLConnection;
import java.net.NoRouteToHostException;
import java.net.SocketTimeoutException;
import java.net.URL;
import java.net.UnknownHostException;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;

/** What Mosaic's services need from Android. Called by crates/mosaic_rt/src/services/android.rs. */
final class Services implements Application.ActivityLifecycleCallbacks {
    /** The program. */
    private static Application app;
    /** What the user sees of it, to ask for a permission or to open something. */
    private static volatile Activity activity;

    private static final String PERMISSION = "android.permission.POST_NOTIFICATIONS";
    private static int messages;
    /** How often an activity came to the front. */
    private static int resumed;

    private Services() {}

    /** Called once, before the program starts, on the main thread. */
    static void start() throws Exception {
        if (app == null) {
            app = (Application) Class.forName("android.app.ActivityThread").getMethod("currentApplication").invoke(null);
            app.registerActivityLifecycleCallbacks(new Services());
        }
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

    /**
     * Sends a request and waits for the answer.
     *
     * @param headers a name, its value, and so on
     * @param redirects whether an answer that leads elsewhere is followed
     * @return the status, the headers as names and values, the body, and the address that answered
     */
    static Object[] send(String address, String method, String[] headers, byte[] body, int timeout, boolean redirects) throws IOException {
        long end = System.nanoTime() + timeout * 1_000_000L;
        // The class follows redirects, but not from http to https, which are the most common ones.
        for (int followed = 0; ; followed++) {
            HttpURLConnection connection = (HttpURLConnection) new URL(address).openConnection();
            try {
                connection.setConnectTimeout(left(end));
                connection.setReadTimeout(left(end));
                setMethod(connection, method);
                connection.setInstanceFollowRedirects(false);
                connection.setUseCaches(false);
                for (int i = 0; i < headers.length; i += 2) {
                    connection.addRequestProperty(headers[i], headers[i + 1]);
                }
                if (body.length > 0) {
                    connection.setDoOutput(true);
                    connection.setFixedLengthStreamingMode(body.length);
                    try (OutputStream out = connection.getOutputStream()) {
                        out.write(body);
                    }
                }
                connection.setReadTimeout(left(end));
                int status = connection.getResponseCode();
                String to = connection.getHeaderField("Location");
                boolean isRedirect = status == 301 || status == 302 || status == 303 || status == 307 || status == 308;
                if (redirects && isRedirect && to != null) {
                    if (followed == 20) {
                        throw new IOException("The server sent the program to other addresses without end");
                    }
                    URL next = new URL(new URL(address), to);
                    if (!next.getProtocol().equals("http") && !next.getProtocol().equals("https")) {
                        throw new IOException("The server sent the program to an address that isn't a web address");
                    }
                    if (!sameServer(new URL(address), next)) {
                        headers = withoutSecrets(headers);
                    }
                    address = next.toString();
                    // As browsers do it.
                    if (status == 303 && !method.equals("HEAD") || (status == 301 || status == 302) && method.equals("POST")) {
                        method = "GET";
                        body = new byte[0];
                    }
                    continue;
                }
                List<String> got = new ArrayList<>();
                for (Map.Entry<String, List<String>> header : connection.getHeaderFields().entrySet()) {
                    if (header.getKey() != null) {
                        for (String value : header.getValue()) {
                            got.add(header.getKey());
                            got.add(value);
                        }
                    }
                }
                return new Object[] {new int[] {status}, got.toArray(new String[0]), read(connection, status, end), address};
            } finally {
                connection.disconnect();
            }
        }
    }

    private static int left(long end) throws SocketTimeoutException {
        long ms = (end - System.nanoTime()) / 1_000_000L;
        if (ms <= 0) {
            throw new SocketTimeoutException();
        }
        return (int) Math.min(ms, Integer.MAX_VALUE);
    }

    private static boolean sameServer(URL a, URL b) {
        int portA = a.getPort() < 0 ? a.getDefaultPort() : a.getPort();
        int portB = b.getPort() < 0 ? b.getDefaultPort() : b.getPort();
        return a.getHost().equalsIgnoreCase(b.getHost()) && a.getProtocol().equals(b.getProtocol()) && portA == portB;
    }

    /** Another server must not get what is meant for the first one. */
    private static String[] withoutSecrets(String[] headers) {
        List<String> rest = new ArrayList<>();
        for (int i = 0; i < headers.length; i += 2) {
            if (!headers[i].equalsIgnoreCase("Authorization") && !headers[i].equalsIgnoreCase("Cookie")) {
                rest.add(headers[i]);
                rest.add(headers[i + 1]);
            }
        }
        return rest.toArray(new String[0]);
    }

    private static void setMethod(HttpURLConnection connection, String method) throws IOException {
        try {
            connection.setRequestMethod(method);
        } catch (java.net.ProtocolException error) {
            // PATCH, which only the class from 2014 and later knows.
            connection.setRequestMethod("POST");
            connection.setRequestProperty("X-HTTP-Method-Override", method);
        }
    }

    private static byte[] read(HttpURLConnection connection, int status, long end) throws IOException {
        InputStream in = status >= 400 ? connection.getErrorStream() : connection.getInputStream();
        ByteArrayOutputStream all = new ByteArrayOutputStream();
        if (in != null) {
            byte[] part = new byte[1 << 16];
            for (int count; (count = in.read(part)) >= 0; ) {
                all.write(part, 0, count);
                connection.setReadTimeout(left(end));
            }
        }
        return all.toByteArray();
    }

    /** What an error of `send` means: 0 no connection, 1 too slow, 2 something else. */
    static int kind(Throwable error) {
        if (error instanceof SocketTimeoutException) {
            return 1;
        }
        boolean isOffline = error instanceof UnknownHostException || error instanceof ConnectException || error instanceof NoRouteToHostException;
        return isOffline ? 0 : 2;
    }

    /** Whether messages may be shown. Older systems don't ask anybody. */
    private static boolean mayShow() {
        return Build.VERSION.SDK_INT < 33 || may(PERMISSION);
    }

    private static boolean may(String permission) {
        return app.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED;
    }

    /** Lets the user decide whether messages may be shown, and waits for that. Not for the main thread. */
    static boolean ask() throws InterruptedException {
        return mayShow() || ask(PERMISSION);
    }

    /** The same for the microphone. A program that doesn't name the permission in its manifest gets a no, without a question. */
    static boolean askToRecord() throws InterruptedException {
        return ask(android.Manifest.permission.RECORD_AUDIO);
    }

    private static boolean ask(String permission) throws InterruptedException {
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

    /** Shows a message. Newer systems let the user decide first; then this one isn't shown yet. */
    @SuppressWarnings("deprecation") // There is no other way on older systems.
    static boolean show(String title, String text) throws Exception {
        if (!mayShow()) {
            Activity current = activity;
            if (current != null) {
                current.runOnUiThread(() -> current.requestPermissions(new String[] {PERMISSION}, 0x4d6f));
            }
            return false;
        }
        NotificationManager manager = (NotificationManager) app.getSystemService(Context.NOTIFICATION_SERVICE);
        Notification.Builder builder = new Notification.Builder(app);
        if (Build.VERSION.SDK_INT >= 26) {
            // By name, so that this can be compiled for older systems.
            Class<?> channel = Class.forName("android.app.NotificationChannel");
            String name = app.getApplicationInfo().loadLabel(app.getPackageManager()).toString();
            Object made = channel.getConstructor(String.class, CharSequence.class, int.class).newInstance("mosaic", name, 3);
            NotificationManager.class.getMethod("createNotificationChannel", channel).invoke(manager, made);
            Notification.Builder.class.getMethod("setChannelId", String.class).invoke(builder, "mosaic");
        }
        int icon = app.getApplicationInfo().icon;
        builder.setContentTitle(title).setContentText(text).setAutoCancel(true);
        builder.setSmallIcon(icon != 0 ? icon : android.R.drawable.ic_dialog_info);
        Intent open = app.getPackageManager().getLaunchIntentForPackage(app.getPackageName());
        if (open != null) {
            int immutable = Build.VERSION.SDK_INT >= 23 ? 1 << 26 : 0;
            builder.setContentIntent(android.app.PendingIntent.getActivity(app, 0, open, immutable));
        }
        int id;
        synchronized (Services.class) {
            id = ++messages;
        }
        manager.notify(id, builder.build());
        return true;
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
