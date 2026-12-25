package dev.mosaic;

import android.app.Notification;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.pm.PackageManager;
import android.net.Uri;
import android.os.Build;
import java.security.SecureRandom;
import java.util.ArrayList;
import java.util.List;

/**
 * Notifications of the program, each with its number. There is one of these from the first notification on.
 *
 * <p>From Android 13 on the user has to allow them, which the manifest has to say: {@code <uses-permission
 * android:name="android.permission.POST_NOTIFICATIONS"/>}. The question comes with the first one.
 */
final class Notes extends BroadcastReceiver {
    // What happened to one, for native code. Buttons are the numbers from ACTION on.
    private static final int SHOWN = 0;
    private static final int REFUSED = 1;
    private static final int CLICKED = 2;
    private static final int CLOSED = 3;
    private static final int ACTION = 4;

    private static final String PERMISSION = "android.permission.POST_NOTIFICATIONS";
    private static final String CHANNEL = "mosaic";
    /** The action of the intents that say what the user did, and the scheme of their addresses: {@code mosaic-notification:run/number/event}. */
    private static final String USED = "dev.mosaic.NOTIFICATION";
    private static final String SCHEME = "mosaic-notification";
    /** So that it isn't the answer to another question. */
    private static final int QUESTION = 0x6e6f;

    private final MosaicActivity activity;
    private final NotificationManager manager;
    /** Nobody else knows it, and another run has another one. So an intent with it is about a notification of this run. */
    private final String run = Long.toHexString(new SecureRandom().nextLong());
    /** Those that wait until the user has decided: the number, and what it shows. */
    private final List<Object[]> waiting = new ArrayList<>();
    /** The numbers of those that are there. */
    private final List<Integer> open = new ArrayList<>();

    Notes(MosaicActivity activity) {
        this.activity = activity;
        manager = (NotificationManager) activity.getSystemService(Context.NOTIFICATION_SERVICE);
        IntentFilter filter = new IntentFilter(USED);
        filter.addDataScheme(SCHEME);
        if (Build.VERSION.SDK_INT < 26) {
            activity.registerReceiver(this, filter);
            return;
        }
        final int notExported = 4;
        try {
            // What is newer than Android 7 is found by name, so that this can be compiled for older systems.
            Context.class
                    .getMethod("registerReceiver", BroadcastReceiver.class, IntentFilter.class, int.class)
                    .invoke(activity, this, filter, notExported);
        } catch (ReflectiveOperationException e) {
            throw new IllegalStateException(e);
        }
    }

    /** The activity is gone. The notifications stay. */
    void end() {
        activity.unregisterReceiver(this);
    }

    void show(int number, String title, String text, String[] actions) {
        forget(number);
        if (Build.VERSION.SDK_INT >= 33 && activity.checkSelfPermission(PERMISSION) != PackageManager.PERMISSION_GRANTED) {
            waiting.add(new Object[] {number, title, text, actions});
            if (waiting.size() == 1) {
                activity.requestPermissions(new String[] {PERMISSION}, QUESTION);
            }
            return;
        }
        if (Build.VERSION.SDK_INT >= 24 && !manager.areNotificationsEnabled()) {
            activity.notification(number, REFUSED);
            return;
        }
        manager.notify(run, number, build(number, title, text, actions));
        open.add(number);
        activity.notification(number, SHOWN);
    }

    void withdraw(int number) {
        forget(number);
        manager.cancel(run, number);
    }

    private void forget(Integer number) {
        open.remove(number);
        for (int i = waiting.size() - 1; i >= 0; i--) {
            // The question stays open, and the first one that waits has asked it.
            if (number.equals(waiting.get(i)[0])) {
                waiting.get(i)[0] = null;
            }
        }
    }

    /** The user has decided. False when it was about something else. */
    boolean onAnswer(int question) {
        if (question != QUESTION) {
            return false;
        }
        List<Object[]> all = new ArrayList<>(waiting);
        waiting.clear();
        boolean allowed = activity.checkSelfPermission(PERMISSION) == PackageManager.PERMISSION_GRANTED;
        for (Object[] one : all) {
            if (one[0] == null) {
                continue;
            }
            if (allowed) {
                show((Integer) one[0], (String) one[1], (String) one[2], (String[]) one[3]);
            } else {
                activity.notification((Integer) one[0], REFUSED);
            }
        }
        return true;
    }

    @SuppressWarnings("deprecation") // The replacements are newer than some of the systems that this runs on.
    private Notification build(int number, String title, String text, String[] actions) {
        Notification.Builder builder = new Notification.Builder(activity);
        if (Build.VERSION.SDK_INT >= 26) {
            try {
                Class<?> channel = Class.forName("android.app.NotificationChannel");
                CharSequence name = activity.getApplicationInfo().loadLabel(activity.getPackageManager());
                Object made = channel.getConstructor(String.class, CharSequence.class, int.class).newInstance(CHANNEL, name, 3);
                NotificationManager.class.getMethod("createNotificationChannel", channel).invoke(manager, made);
                Notification.Builder.class.getMethod("setChannelId", String.class).invoke(builder, CHANNEL);
            } catch (ReflectiveOperationException e) {
                throw new IllegalStateException(e);
            }
        }
        int icon = activity.getApplicationInfo().icon;
        builder.setContentTitle(title).setContentText(text).setAutoCancel(true).setShowWhen(true);
        builder.setStyle(new Notification.BigTextStyle().bigText(text));
        builder.setSmallIcon(icon != 0 ? icon : android.R.drawable.ic_dialog_info);
        builder.setContentIntent(toActivity(number, CLICKED));
        for (int i = 0; i < actions.length; i++) {
            builder.addAction(0, actions[i], toActivity(number, ACTION + i));
        }
        builder.setDeleteIntent(PendingIntent.getBroadcast(activity, 0, used(number, CLOSED), PendingIntent.FLAG_IMMUTABLE));
        return builder.build();
    }

    /** Brings the program to the front, which from Android 12 on nothing else can do after a click. */
    private PendingIntent toActivity(int number, int event) {
        Intent intent = used(number, event).setClass(activity, activity.getClass());
        intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_SINGLE_TOP);
        return PendingIntent.getActivity(activity, 0, intent, PendingIntent.FLAG_IMMUTABLE);
    }

    private Intent used(int number, int event) {
        Uri address = Uri.fromParts(SCHEME, run + "/" + number + "/" + event, null);
        return new Intent(USED, address).setPackage(activity.getPackageName());
    }

    /** The user has closed one. */
    @Override
    public void onReceive(Context context, Intent intent) {
        onUsed(intent);
    }

    static boolean isAbout(Intent intent) {
        return USED.equals(intent.getAction());
    }

    /** The user did something with one. */
    void onUsed(Intent intent) {
        Uri address = intent.getData();
        String[] parts = address == null ? new String[0] : address.getSchemeSpecificPart().split("/");
        if (parts.length != 3 || !parts[0].equals(run)) {
            return;
        }
        Integer number = Integer.valueOf(parts[1]);
        if (open.remove(number)) {
            // Those with buttons stay otherwise.
            manager.cancel(run, number);
            activity.notification(number, Integer.parseInt(parts[2]));
        }
    }
}
