package dev.mosaic;

import android.app.Activity;
import android.app.AlertDialog;
import android.app.Application;
import android.app.Notification;
import android.app.NotificationManager;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.os.Build;
import android.os.Bundle;
import android.speech.tts.TextToSpeech;
import android.speech.tts.UtteranceProgressListener;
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
import java.util.Arrays;
import java.util.HashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.zip.ZipException;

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
    /** Connections whose answers come in parts, by their numbers. Null until there is one. */
    private static final Map<Integer, HttpURLConnection> open = new HashMap<>();
    /** How many bytes of their bodies have left. */
    private static final Map<Integer, Integer> sent = new HashMap<>();
    private static int opened;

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
     * @param redirects whether an answer that leads elsewhere is followed, which is only for what is asked without a body and without secrets
     * @param most how many bytes of the answer are wanted
     * @param number from `begin` for an answer in parts: `next` gives its body, and `timeout` is that of each step. Otherwise 0
     * @return the status, the headers as names and values, the body, and the address that answered
     */
    static Object[] send(String address, String method, String[] headers, byte[] body, int timeout, boolean redirects, int most, int number) throws IOException {
        long end = System.nanoTime() + (number == 0 ? timeout * 1_000_000L : Long.MAX_VALUE / 2);
        // The class follows redirects, but not from http to https, which are the most common ones.
        for (int followed = 0; ; followed++) {
            HttpURLConnection connection = (HttpURLConnection) new URL(address).openConnection();
            boolean stays = false;
            try {
                if (number != 0) {
                    keep(number, connection);
                }
                connection.setConnectTimeout(Math.min(timeout, left(end)));
                connection.setReadTimeout(Math.min(timeout, left(end)));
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
                        for (int at = 0; at < body.length; ) {
                            int count = Math.min(body.length - at, 1 << 16);
                            out.write(body, at, count);
                            at += count;
                            synchronized (open) {
                                if (open.containsKey(number)) {
                                    sent.put(number, at);
                                }
                            }
                        }
                    }
                }
                connection.setReadTimeout(Math.min(timeout, left(end)));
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
                    address = next.toString();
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
                stays = number != 0;
                byte[] all = stays ? new byte[0] : read(connection, status, end, most);
                return new Object[] {new int[] {status}, got.toArray(new String[0]), all, address};
            } finally {
                if (!stays) {
                    connection.disconnect();
                }
            }
        }
    }

    /** The number for an answer in parts, which `close` ends at any time. */
    static int begin() {
        synchronized (open) {
            open.put(++opened, null);
            return opened;
        }
    }

    private static void keep(int number, HttpURLConnection connection) throws IOException {
        synchronized (open) {
            if (!open.containsKey(number)) {
                throw new IOException("closed");
            }
            open.put(number, connection);
        }
    }

    /** How many bytes of the body have left that goes with this number. */
    static int sent(int number) {
        synchronized (open) {
            Integer count = sent.get(number);
            return count == null ? 0 : count;
        }
    }

    /** Waits for more of an answer. Nothing at its end. */
    static byte[] next(int number) throws IOException {
        HttpURLConnection connection;
        synchronized (open) {
            connection = open.get(number);
        }
        if (connection == null) {
            return new byte[0];
        }
        try {
            InputStream in = body(connection, connection.getResponseCode());
            byte[] part = new byte[1 << 16];
            int count = in == null ? -1 : in.read(part);
            return Arrays.copyOf(part, Math.max(count, 0));
        } catch (SocketTimeoutException | ZipException error) {
            throw error;
        } catch (IOException error) {
            // It broke in the middle.
            throw new ConnectException(error.toString());
        }
    }

    /** Ends an answer in parts, also while another thread waits for something of it. */
    static void close(int number) {
        HttpURLConnection connection;
        synchronized (open) {
            connection = open.remove(number);
            sent.remove(number);
        }
        if (connection != null) {
            connection.disconnect();
        }
    }

    private static int left(long end) throws SocketTimeoutException {
        long ms = (end - System.nanoTime()) / 1_000_000L;
        if (ms <= 0) {
            throw new SocketTimeoutException();
        }
        return (int) Math.min(ms, Integer.MAX_VALUE);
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

    private static InputStream body(HttpURLConnection connection, int status) throws IOException {
        return status >= 400 ? connection.getErrorStream() : connection.getInputStream();
    }

    private static byte[] read(HttpURLConnection connection, int status, long end, int most) throws IOException {
        InputStream in = body(connection, status);
        ByteArrayOutputStream all = new ByteArrayOutputStream();
        if (in != null) {
            byte[] part = new byte[1 << 16];
            for (int count; all.size() < most && (count = in.read(part)) >= 0; ) {
                all.write(part, 0, Math.min(count, most - all.size()));
                connection.setReadTimeout(left(end));
            }
        }
        return all.toByteArray();
    }

    /** What an error of `send` or `next` means: 0 no connection, 1 too slow, 2 something else. */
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
        return mayShow() || ask(PERMISSION, "");
    }

    /** The same for the microphone. A program that doesn't name the permission in its manifest gets a no, without a question. */
    static boolean askToRecord(String reason) throws InterruptedException {
        return ask(android.Manifest.permission.RECORD_AUDIO, reason);
    }

    static boolean askToSee(String reason) throws InterruptedException {
        return ask(android.Manifest.permission.CAMERA, reason);
    }

    /** By how many quarters the screen is turned. */
    static int turned() {
        Activity current = activity;
        return current == null ? 0 : current.getWindowManager().getDefaultDisplay().getRotation();
    }

    /** Somebody who has said no once reads the reason first, if there is one. */
    private static boolean ask(String permission, String reason) throws InterruptedException {
        Activity current = activity;
        if (may(permission) || current == null) {
            return may(permission);
        }
        if (!reason.isEmpty() && current.shouldShowRequestPermissionRationale(permission) && !agrees(current, reason)) {
            return false;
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

    /** Shows a text with a button to go on, and waits for it. */
    private static boolean agrees(Activity current, String reason) throws InterruptedException {
        CountDownLatch isAnswered = new CountDownLatch(1);
        AtomicBoolean goesOn = new AtomicBoolean();
        current.runOnUiThread(() -> {
            // An activity that is about to go shows nothing any more.
            if (current.isFinishing()) {
                isAnswered.countDown();
                return;
            }
            new AlertDialog.Builder(current)
                    .setMessage(reason)
                    .setPositiveButton(android.R.string.ok, (dialog, button) -> goesOn.set(true))
                    .setNegativeButton(android.R.string.cancel, null)
                    .setOnDismissListener(dialog -> isAnswered.countDown())
                    .show();
        });
        return isAnswered.await(300, TimeUnit.SECONDS) && goesOn.get();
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

    private static final Object SPEAKING = new Object();
    /** The voice of the system. Null until a text is read aloud. */
    private static TextToSpeech voice;
    /** What the voice said about its start, or 1 as long as it hasn't. */
    private static volatile int started = 1;
    /** The number of the text that is read now, less than 0, and how many parts of it are left. */
    private static int spoken;
    private static int left;
    /** A part couldn't be read. */
    private static boolean failed;

    /**
     * Begins to read a text aloud. Gives its number, which is less than 0, or why not: a case of Spoken in crates/mosaic_abi/src/lib.rs. Not for the
     * main thread, on which the voice says that it is ready.
     */
    static int speak(String text, String language) throws InterruptedException {
        // Not the lock of the others: the voice may take seconds to start, and the next text can come meanwhile.
        synchronized (SPEAKING) {
            return speakAlone(text, language);
        }
    }

    private static int speakAlone(String text, String language) throws InterruptedException {
        if (voice == null) {
            started = 1;
            voice = new TextToSpeech(app, how -> started = how);
            for (int i = 0; i < 200 && started == 1; i++) {
                Thread.sleep(50);
            }
            if (started != TextToSpeech.SUCCESS) {
                voice.shutdown();
                voice = null;
                return 1;
            }
            voice.setOnUtteranceProgressListener(new UtteranceProgressListener() {
                @Override
                public void onStart(String id) {}

                @Override
                public void onDone(String id) {
                    ended(id, false);
                }

                @Override
                @SuppressWarnings("deprecation") // The other one calls it.
                public void onError(String id) {
                    ended(id, true);
                }
            });
        }
        if (voice.setLanguage(Locale.forLanguageTag(language)) < TextToSpeech.LANG_AVAILABLE) {
            return 3;
        }
        List<String> parts = new ArrayList<>();
        int most = TextToSpeech.getMaxSpeechInputLength() - 1;
        for (int from = 0; from < text.length(); ) {
            int to = Math.min(text.length(), from + most);
            if (to < text.length()) {
                // Not in the middle of a word, nor of a letter.
                int space = text.lastIndexOf(' ', to);
                to = space > from ? space : Character.isHighSurrogate(text.charAt(to - 1)) ? to - 1 : to;
            }
            parts.add(text.substring(from, to));
            from = to;
        }
        int number;
        synchronized (Services.class) {
            number = --spoken;
            left = parts.size();
            failed = false;
        }
        // The first one ends what is still being read.
        int how = TextToSpeech.QUEUE_FLUSH;
        for (String part : parts) {
            if (voice.speak(part, how, null, String.valueOf(number)) != TextToSpeech.SUCCESS) {
                voice.stop();
                return 4;
            }
            how = TextToSpeech.QUEUE_ADD;
        }
        return number;
    }

    private static synchronized void ended(String id, boolean isWrong) {
        // One that was stopped can still tell its end.
        if (id.equals(String.valueOf(spoken))) {
            left--;
            failed |= isWrong;
        }
    }

    /** -1 as long as the text with this number is read, and then a case of Spoken. */
    static synchronized int spoken(int number) {
        return number != spoken ? 0 : failed ? 4 : left > 0 ? -1 : 0;
    }

    /** Nobody wants to hear more of this one. Another one may have begun already. */
    static synchronized void hush(int number) {
        if (number == spoken) {
            voice.stop();
        }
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
