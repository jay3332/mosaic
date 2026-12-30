package dev.mosaic;

import android.app.AlarmManager;
import android.app.Notification;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.SharedPreferences;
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
final class Notes extends BroadcastReceiver implements Part {
    // What happened to one, for native code. Buttons are the numbers from ACTION on.
    private static final int SHOWN = 0;
    private static final int REFUSED = 1;
    private static final int CLICKED = 2;
    private static final int CLOSED = 3;
    private static final int ACTION = 4;
    private static final int PLANNED = -1;
    private static final int UNPLANNED = -2;

    private static final String PERMISSION = "android.permission.POST_NOTIFICATIONS";
    private static final String CHANNEL = "mosaic";
    private static final String USED = MosaicActivity.NOTIFICATION;
    /** The scheme of the addresses of those intents: {@code mosaic-notification:run/number/event}. */
    private static final String SCHEME = "mosaic-notification";
    /** The scheme of the addresses of those at a time: {@code mosaic-planned:name}. They are also their tags. */
    private static final String LATER = "mosaic-planned";
    /** What an intent brings along for a notification with a place: that, and what {@link #key} gives. */
    private static final String PLACE = "dev.mosaic.place";
    private static final String KEY = "dev.mosaic.key";
    /** How many parts one of those has that wait and are for a time. */
    private static final int PLANNING = 6;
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

    /** The notifications stay. */
    @Override
    public void end() {
        activity.unregisterReceiver(this);
    }

    void show(int number, String title, String text, String[] actions, String place) {
        forget(number);
        if (mustAsk(new Object[] {number, title, text, actions, place})) {
            return;
        }
        if (Build.VERSION.SDK_INT >= 24 && !manager.areNotificationsEnabled()) {
            activity.notification(number, REFUSED);
            return;
        }
        manager.notify(run, number, build(number, title, text, actions, place));
        open.add(number);
        activity.notification(number, SHOWN);
    }

    /** Keeps this one until the user has decided. False if nobody has to be asked. */
    private boolean mustAsk(Object[] one) {
        if (Build.VERSION.SDK_INT < 33 || activity.checkSelfPermission(PERMISSION) == PackageManager.PERMISSION_GRANTED) {
            return false;
        }
        waiting.add(one);
        if (waiting.size() == 1) {
            activity.requestPermissions(new String[] {PERMISSION}, QUESTION);
        }
        return true;
    }

    /**
     * Has the system start {@link Alarm} at a time, in ms since 1970, also when the program has ended by then. The user may allow it only after a
     * while.
     */
    void plan(int number, String name, long time, String title, String text, String place) {
        withdrawPlanned(name);
        Intent intent = alarm(name).putExtra("title", title).putExtra("text", text).putExtra("activity", activity.getClass().getName());
        if (!place.isEmpty()) {
            intent.putExtra(PLACE, place);
        }
        if (activity.getPackageManager().queryBroadcastReceivers(intent, 0).isEmpty()) {
            activity.notification(number, UNPLANNED);
            return;
        }
        if (mustAsk(new Object[] {number, name, time, title, text, place})) {
            return;
        }
        if (Build.VERSION.SDK_INT >= 24 && !manager.areNotificationsEnabled()) {
            activity.notification(number, REFUSED);
            return;
        }
        if (time <= System.currentTimeMillis()) {
            new Alarm().onReceive(activity, intent);
        } else {
            int flags = PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT;
            // To the minute it would need a permission that stores only give to clocks and calendars.
            alarms().setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, time, PendingIntent.getBroadcast(activity, 0, intent, flags));
        }
        activity.notification(number, PLANNED);
    }

    void withdrawPlanned(String name) {
        for (int i = waiting.size() - 1; i >= 0; i--) {
            Object[] one = waiting.get(i);
            if (one[0] != null && one.length == PLANNING && name.equals(one[1])) {
                activity.notification((Integer) one[0], REFUSED);
                one[0] = null;
            }
        }
        int flags = PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_NO_CREATE;
        PendingIntent planned = PendingIntent.getBroadcast(activity, 0, alarm(name), flags);
        if (planned != null) {
            alarms().cancel(planned);
            planned.cancel();
        }
        manager.cancel(alarm(name).getDataString(), 0);
    }

    private AlarmManager alarms() {
        return (AlarmManager) activity.getSystemService(Context.ALARM_SERVICE);
    }

    private Intent alarm(String name) {
        return new Intent(activity, Alarm.class).setData(Uri.fromParts(LATER, name, null));
    }

    /**
     * Shows one at its time. The manifest needs it, or else nothing can be planned:
     *
     * <pre>{@code
     * <receiver android:name="dev.mosaic.Notes$Alarm" android:exported="false" />
     * }</pre>
     */
    public static final class Alarm extends BroadcastReceiver {
        @Override
        public void onReceive(Context context, Intent intent) {
            Notification.Builder builder = begin(context, intent.getStringExtra("title"), intent.getStringExtra("text"));
            String place = intent.getStringExtra(PLACE);
            Intent open;
            if (place == null) {
                open = context.getPackageManager().getLaunchIntentForPackage(context.getPackageName());
            } else {
                // Its address makes it another one than that of any other message.
                open = new Intent(USED, intent.getData()).setClassName(context, intent.getStringExtra("activity"));
                open.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_SINGLE_TOP);
                open.putExtra(PLACE, place).putExtra(KEY, key(context));
            }
            if (open != null) {
                int flags = PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT;
                builder.setContentIntent(PendingIntent.getActivity(context, 0, open, flags));
            }
            NotificationManager manager = (NotificationManager) context.getSystemService(Context.NOTIFICATION_SERVICE);
            manager.notify(intent.getDataString(), 0, builder.build());
        }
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

    @Override
    public boolean onAnswer(int question) {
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
            if (allowed && one.length == PLANNING) {
                plan((Integer) one[0], (String) one[1], (Long) one[2], (String) one[3], (String) one[4], (String) one[5]);
            } else if (allowed) {
                show((Integer) one[0], (String) one[1], (String) one[2], (String[]) one[3], (String) one[4]);
            } else {
                activity.notification((Integer) one[0], REFUSED);
            }
        }
        return true;
    }

    @SuppressWarnings("deprecation") // The replacements are newer than some of the systems that this runs on.
    private static Notification.Builder begin(Context context, String title, String text) {
        NotificationManager manager = (NotificationManager) context.getSystemService(Context.NOTIFICATION_SERVICE);
        Notification.Builder builder = new Notification.Builder(context);
        if (Build.VERSION.SDK_INT >= 26) {
            try {
                Class<?> channel = Class.forName("android.app.NotificationChannel");
                CharSequence name = context.getApplicationInfo().loadLabel(context.getPackageManager());
                Object made = channel.getConstructor(String.class, CharSequence.class, int.class).newInstance(CHANNEL, name, 3);
                NotificationManager.class.getMethod("createNotificationChannel", channel).invoke(manager, made);
                Notification.Builder.class.getMethod("setChannelId", String.class).invoke(builder, CHANNEL);
            } catch (ReflectiveOperationException e) {
                throw new IllegalStateException(e);
            }
        }
        int icon = context.getApplicationInfo().icon;
        builder.setContentTitle(title).setContentText(text).setAutoCancel(true).setShowWhen(true);
        builder.setStyle(new Notification.BigTextStyle().bigText(text));
        return builder.setSmallIcon(icon != 0 ? icon : android.R.drawable.ic_dialog_info);
    }

    @SuppressWarnings("deprecation")
    private Notification build(int number, String title, String text, String[] actions, String place) {
        Notification.Builder builder = begin(activity, title, text);
        builder.setContentIntent(toActivity(number, CLICKED, place));
        for (int i = 0; i < actions.length; i++) {
            builder.addAction(0, actions[i], toActivity(number, ACTION + i, place));
        }
        builder.setDeleteIntent(PendingIntent.getBroadcast(activity, 0, used(number, CLOSED), PendingIntent.FLAG_IMMUTABLE));
        return builder.build();
    }

    /** Brings the program to the front, which from Android 12 on nothing else can do after a click. */
    private PendingIntent toActivity(int number, int event, String place) {
        Intent intent = used(number, event).setClass(activity, activity.getClass());
        if (!place.isEmpty()) {
            intent.putExtra(PLACE, place).putExtra(KEY, key(activity));
        }
        intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_SINGLE_TOP);
        return PendingIntent.getActivity(activity, 0, intent, PendingIntent.FLAG_IMMUTABLE);
    }

    private Intent used(int number, int event) {
        Uri address = Uri.fromParts(SCHEME, run + "/" + number + "/" + event, null);
        return new Intent(USED, address).setPackage(activity.getPackageName());
    }

    /** What only this program knows, in every run. Any other program can start the activity too, but not with a place. */
    private static String key(Context context) {
        SharedPreferences kept = context.getSharedPreferences("mosaic.notes", Context.MODE_PRIVATE);
        String key = kept.getString(KEY, null);
        if (key == null) {
            key = Long.toHexString(new SecureRandom().nextLong()) + Long.toHexString(new SecureRandom().nextLong());
            kept.edit().putString(KEY, key).apply();
        }
        return key;
    }

    /** The place of a notification of another run, or of one at a time, that the user has clicked. Null if there is none. */
    private static String placeOf(Context context, Intent intent) {
        String place = intent.getStringExtra(PLACE);
        // Whoever opens the program again from the list of the last ones has clicked nothing.
        if (place == null || (intent.getFlags() & Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY) != 0) {
            return null;
        }
        if (!key(context).equals(intent.getStringExtra(KEY))) {
            return null;
        }
        Uri address = intent.getData();
        String[] parts = address == null ? new String[0] : address.getSchemeSpecificPart().split("/");
        if (parts.length == 3 && SCHEME.equals(address.getScheme())) {
            // Those with buttons stay otherwise.
            NotificationManager manager = (NotificationManager) context.getSystemService(Context.NOTIFICATION_SERVICE);
            manager.cancel(parts[0], Integer.parseInt(parts[1]));
        }
        return place;
    }

    /** The user has closed one. */
    @Override
    public void onReceive(Context context, Intent intent) {
        onUsed(intent);
    }

    /** One of another run starts the program, and says where to. */
    @Override
    public void onIntent(Intent intent) {
        String place = onUsed(intent) ? null : placeOf(activity, intent);
        if (place != null) {
            activity.place(place);
        }
    }

    /** The user did something with one. False if it isn't of this run. */
    private boolean onUsed(Intent intent) {
        Uri address = intent.getData();
        String[] parts = address == null ? new String[0] : address.getSchemeSpecificPart().split("/");
        if (parts.length != 3 || !parts[0].equals(run)) {
            return false;
        }
        Integer number = Integer.valueOf(parts[1]);
        if (open.remove(number)) {
            // Those with buttons stay otherwise.
            manager.cancel(run, number);
            activity.notification(number, Integer.parseInt(parts[2]));
        }
        return true;
    }
}
