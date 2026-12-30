package dev.mosaic;

import android.app.Activity;
import android.app.Notification;
import android.app.NotificationManager;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.os.Build;

/** Messages of the system. Only in programs that show some. */
final class Messages {
    private static final String PERMISSION = "android.permission.POST_NOTIFICATIONS";
    private static int messages;

    private Messages() {}

    /** Whether messages may be shown. Older systems don't ask anybody. */
    private static boolean mayShow() {
        return Build.VERSION.SDK_INT < 33 || Services.app.checkSelfPermission(PERMISSION) == PackageManager.PERMISSION_GRANTED;
    }

    /** Lets the user decide whether messages may be shown, and waits for that. Not for the main thread. */
    static boolean ask() throws InterruptedException {
        Activity current = Services.activity();
        if (mayShow() || current == null) {
            return mayShow();
        }
        long end = System.nanoTime() + 300_000_000_000L;
        synchronized (Services.class) {
            int before = Services.resumed;
            current.runOnUiThread(() -> current.requestPermissions(new String[] {PERMISSION}, 0x4d6f));
            // The question is in front of the activity, which comes back when it was answered.
            while (Services.resumed == before && !mayShow() && System.nanoTime() < end) {
                Services.class.wait(1000);
            }
        }
        return mayShow();
    }

    /** Shows a message. Newer systems let the user decide first; then this one isn't shown yet. */
    @SuppressWarnings("deprecation") // There is no other way on older systems.
    static boolean show(String title, String text) throws Exception {
        if (!mayShow()) {
            Activity current = Services.activity();
            if (current != null) {
                current.runOnUiThread(() -> current.requestPermissions(new String[] {PERMISSION}, 0x4d6f));
            }
            return false;
        }
        NotificationManager manager = (NotificationManager) Services.app.getSystemService(Context.NOTIFICATION_SERVICE);
        Notification.Builder builder = new Notification.Builder(Services.app);
        if (Build.VERSION.SDK_INT >= 26) {
            // By name, so that this can be compiled for older systems.
            Class<?> channel = Class.forName("android.app.NotificationChannel");
            String name = Services.app.getApplicationInfo().loadLabel(Services.app.getPackageManager()).toString();
            Object made = channel.getConstructor(String.class, CharSequence.class, int.class).newInstance("mosaic", name, 3);
            NotificationManager.class.getMethod("createNotificationChannel", channel).invoke(manager, made);
            Notification.Builder.class.getMethod("setChannelId", String.class).invoke(builder, "mosaic");
        }
        int icon = Services.app.getApplicationInfo().icon;
        builder.setContentTitle(title).setContentText(text).setAutoCancel(true);
        builder.setSmallIcon(icon != 0 ? icon : android.R.drawable.ic_dialog_info);
        Intent open = Services.app.getPackageManager().getLaunchIntentForPackage(Services.app.getPackageName());
        if (open != null) {
            int immutable = Build.VERSION.SDK_INT >= 23 ? 1 << 26 : 0;
            builder.setContentIntent(android.app.PendingIntent.getActivity(Services.app, 0, open, immutable));
        }
        int id;
        synchronized (Messages.class) {
            id = ++messages;
        }
        manager.notify(id, builder.build());
        return true;
    }
}
