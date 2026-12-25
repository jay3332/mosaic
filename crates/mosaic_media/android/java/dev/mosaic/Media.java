package dev.mosaic;

import android.app.Application;
import android.app.Notification;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.BroadcastReceiver;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.pm.PackageManager;
import android.content.res.Resources;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.media.AudioManager;
import android.media.MediaMetadata;
import android.media.session.MediaSession;
import android.media.session.PlaybackState;
import android.os.Build;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.os.SystemClock;

/**
 * A player among the notifications, on the lock screen and for the buttons of headphones, and whether the sound belongs to this program. Called on
 * the main thread by crates/mosaic_media/src/control/android.rs, which has the same numbers.
 */
public final class Media extends MediaSession.Callback implements AudioManager.OnAudioFocusChangeListener {
    // What somebody asks for.
    private static final int RESUME = 0;
    private static final int PAUSE = 1;
    private static final int STOP = 2;
    private static final int NEXT = 3;
    private static final int PREVIOUS = 4;
    private static final int SEEK = 5;
    private static final int SKIP = 6;

    // What is so.
    private static final int RUNS = 1;
    private static final int HAS_NEXT = 2;
    private static final int HAS_PREVIOUS = 4;

    /** A button of the notification. */
    private static final String PRESSED = "dev.mosaic.PRESSED";

    private static final String CHANNEL = "mosaic.playing";
    /** How large a cover has to be, in pixels. */
    private static final int ENOUGH = 512;

    /** The program. */
    private static Application app;
    /** Android knows which kind of notification this is. */
    private static boolean hasChannel;
    /** The service, while it is there. */
    private static Keeper keeper;
    /** Whose notification the service shows, and which. */
    private static Media kept;

    private final long id;
    private final int number;
    private final Handler main = new Handler(Looper.getMainLooper());
    private final MediaSession session;
    private final AudioManager audio;
    private final NotificationManager notifications;
    private final PendingIntent open;
    private final BroadcastReceiver receiver = new BroadcastReceiver() {
        @Override
        public void onReceive(Context context, Intent intent) {
            if (!PRESSED.equals(intent.getAction())) {
                // Headphones were pulled out. What was for one person must not be heard by all.
                ask(PAUSE, 0);
            } else if (intent.getLongExtra("id", -1) == id) {
                ask(intent.getIntExtra("what", PAUSE), 0);
            }
        }
    };

    private String title = "";
    private String by = "";
    private String album = "";
    private long length = -1;
    private int facts;
    private Bitmap cover;
    /** Counts the covers, because one that is read late must not replace a newer one. */
    private int covers;
    /** The cover was taken away, and nobody was told yet. */
    private boolean isBare;
    private Notification notification;

    /** Others were asked to be quiet. */
    private boolean hasSound;
    /** It had to stop for a call or something else that is short, and goes on afterwards. */
    private boolean waits;
    private boolean isClosed;

    Media(long id) throws Exception {
        if (app == null) {
            app = (Application) Class.forName("android.app.ActivityThread").getMethod("currentApplication").invoke(null);
        }
        this.id = id;
        number = 0x4d6f0000 + (int) id;
        audio = (AudioManager) app.getSystemService(Context.AUDIO_SERVICE);
        notifications = (NotificationManager) app.getSystemService(Context.NOTIFICATION_SERVICE);
        Intent launch = app.getPackageManager().getLaunchIntentForPackage(app.getPackageName());
        open = launch == null ? null : PendingIntent.getActivity(app, 0, launch, PendingIntent.FLAG_IMMUTABLE);
        session = new MediaSession(app, "mosaic");
        session.setFlags(MediaSession.FLAG_HANDLES_MEDIA_BUTTONS | MediaSession.FLAG_HANDLES_TRANSPORT_CONTROLS);
        session.setCallback(this, main);
        session.setSessionActivity(open);
        IntentFilter filter = new IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY);
        filter.addAction(PRESSED);
        if (Build.VERSION.SDK_INT >= 33) {
            // By name, so that this can be compiled for older systems. Other programs can't press these buttons.
            int notExported = 4;
            Context.class.getMethod("registerReceiver", BroadcastReceiver.class, IntentFilter.class, int.class).invoke(app, receiver, filter, notExported);
        } else {
            app.registerReceiver(receiver, filter);
        }
    }

    private static native void asked(long id, int what, double value);

    private void ask(int what, double value) {
        if (!isClosed) {
            asked(id, what, value);
        }
    }

    /** Takes another cover, as PNG or JPEG, or none. It is shown once it is read. */
    void cover(byte[] bytes) {
        int count = ++covers;
        if (bytes == null) {
            cover = null;
            isBare = true;
            return;
        }
        Runnable read = () -> {
            Bitmap picture = picture(bytes);
            main.post(() -> {
                if (count == covers && !isClosed) {
                    cover = picture;
                    describe();
                    show();
                }
            });
        };
        new Thread(read, "cover").start();
    }

    private static Bitmap picture(byte[] bytes) {
        BitmapFactory.Options options = new BitmapFactory.Options();
        options.inJustDecodeBounds = true;
        BitmapFactory.decodeByteArray(bytes, 0, bytes.length, options);
        options.inJustDecodeBounds = false;
        options.inSampleSize = 1;
        while (Math.min(options.outWidth, options.outHeight) / (options.inSampleSize * 2) >= ENOUGH) {
            options.inSampleSize *= 2;
        }
        return BitmapFactory.decodeByteArray(bytes, 0, bytes.length, options);
    }

    /**
     * Shows this.
     *
     * @param length in milliseconds, or less than 0 if nobody knows it
     * @param position in milliseconds
     */
    void show(String title, String by, String album, long length, long position, float speed, int facts) {
        boolean isNew = !(title.equals(this.title) && by.equals(this.by) && album.equals(this.album)) || length != this.length;
        isNew |= notification == null || isBare;
        boolean isOther = isNew || facts != this.facts;
        isBare = false;
        this.title = title;
        this.by = by;
        this.album = album;
        this.length = length;
        this.facts = facts;
        boolean runs = (facts & RUNS) != 0;
        if (runs) {
            takeSound();
        } else if (!waits) {
            giveSoundBack();
        }
        long actions = PlaybackState.ACTION_PLAY | PlaybackState.ACTION_PAUSE | PlaybackState.ACTION_PLAY_PAUSE | PlaybackState.ACTION_STOP;
        if ((facts & HAS_NEXT) != 0) {
            actions |= PlaybackState.ACTION_SKIP_TO_NEXT;
        }
        if ((facts & HAS_PREVIOUS) != 0) {
            actions |= PlaybackState.ACTION_SKIP_TO_PREVIOUS;
        }
        if (length >= 0) {
            actions |= PlaybackState.ACTION_SEEK_TO;
        }
        int state = runs ? PlaybackState.STATE_PLAYING : PlaybackState.STATE_PAUSED;
        PlaybackState.Builder builder = new PlaybackState.Builder().setActions(actions);
        session.setPlaybackState(builder.setState(state, position, runs ? speed : 0, SystemClock.elapsedRealtime()).build());
        if (isNew) {
            describe();
        }
        session.setActive(true);
        if (isOther) {
            show();
        }
    }

    /** Tells the session what plays. */
    private void describe() {
        MediaMetadata.Builder data = new MediaMetadata.Builder();
        data.putString(MediaMetadata.METADATA_KEY_TITLE, name());
        data.putString(MediaMetadata.METADATA_KEY_ARTIST, by);
        data.putString(MediaMetadata.METADATA_KEY_ALBUM, album);
        data.putLong(MediaMetadata.METADATA_KEY_DURATION, length);
        data.putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, cover);
        session.setMetadata(data.build());
    }

    /** Some systems show nothing at all without a title. */
    private String name() {
        return title.isEmpty() ? label() : title;
    }

    private static String label() {
        return app.getApplicationInfo().loadLabel(app.getPackageManager()).toString();
    }

    /** Shows the notification. */
    private void show() {
        notification = notification();
        if ((facts & RUNS) != 0) {
            kept = this;
            if (keeper != null) {
                keeper.raise();
            } else if (!Keeper.start()) {
                notifications.notify(number, notification);
            }
        } else {
            if (kept == this && keeper != null) {
                keeper.stopForeground(false);
            }
            notifications.notify(number, notification);
        }
    }

    @SuppressWarnings("deprecation") // There is no other way on older systems.
    private Notification notification() {
        Notification.Builder builder = new Notification.Builder(app);
        if (Build.VERSION.SDK_INT >= 26) {
            try {
                if (!hasChannel) {
                    // By name, so that this can be compiled for older systems.
                    Class<?> channel = Class.forName("android.app.NotificationChannel");
                    int low = 2;
                    Object made = channel.getConstructor(String.class, CharSequence.class, int.class).newInstance(CHANNEL, label() + " ♪", low);
                    NotificationManager.class.getMethod("createNotificationChannel", channel).invoke(notifications, made);
                    hasChannel = true;
                }
                Notification.Builder.class.getMethod("setChannelId", String.class).invoke(builder, CHANNEL);
            } catch (ReflectiveOperationException error) {
                throw new IllegalStateException(error);
            }
        }
        boolean runs = (facts & RUNS) != 0;
        builder.setSmallIcon(android.R.drawable.ic_media_play).setLargeIcon(cover);
        builder.setContentTitle(name()).setContentText(by).setContentIntent(open);
        builder.setVisibility(Notification.VISIBILITY_PUBLIC).setCategory(Notification.CATEGORY_TRANSPORT);
        builder.setShowWhen(false).setOnlyAlertOnce(true).setOngoing(runs);
        int count = 1;
        if ((facts & HAS_PREVIOUS) != 0) {
            builder.addAction(button(PREVIOUS, android.R.drawable.ic_media_previous, "prev", "Previous"));
            count++;
        }
        if (runs) {
            builder.addAction(button(PAUSE, android.R.drawable.ic_media_pause, "pause", "Pause"));
        } else {
            builder.addAction(button(RESUME, android.R.drawable.ic_media_play, "play", "Play"));
        }
        if ((facts & HAS_NEXT) != 0) {
            builder.addAction(button(NEXT, android.R.drawable.ic_media_next, "next", "Next"));
            count++;
        }
        int[] small = new int[count];
        for (int i = 0; i < count; i++) {
            small[i] = i;
        }
        Notification.MediaStyle style = new Notification.MediaStyle();
        builder.setStyle(style.setMediaSession(session.getSessionToken()).setShowActionsInCompactView(small));
        return builder.build();
    }

    /** A button. Android has words for these in all of its languages, but doesn't promise them. */
    @SuppressWarnings("deprecation") // The other way needs a newer system, and does the same.
    private Notification.Action button(int what, int icon, String word, String otherwise) {
        Resources system = Resources.getSystem();
        int found = system.getIdentifier("lockscreen_transport_" + word + "_description", "string", "android");
        String text = found == 0 ? otherwise : system.getString(found);
        Intent pressed = new Intent(PRESSED).setPackage(app.getPackageName()).putExtra("id", id).putExtra("what", what);
        int flags = PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT;
        PendingIntent intent = PendingIntent.getBroadcast(app, (int) id * 16 + what, pressed, flags);
        return new Notification.Action.Builder(icon, text, intent).build();
    }

    /** Shows nothing any more. This can't be used afterwards. */
    void close() {
        isClosed = true;
        giveSoundBack();
        app.unregisterReceiver(receiver);
        session.setActive(false);
        session.release();
        if (kept == this) {
            kept = null;
            if (keeper != null) {
                keeper.stopForeground(true);
                keeper.stopSelf();
            }
        }
        notifications.cancel(number);
    }

    /** Asks the others to be quiet. */
    @SuppressWarnings("deprecation") // The other way needs a newer system, and does the same.
    private void takeSound() {
        if (hasSound && !waits) {
            return;
        }
        waits = false;
        hasSound = audio.requestAudioFocus(this, AudioManager.STREAM_MUSIC, AudioManager.AUDIOFOCUS_GAIN) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED;
        if (!hasSound) {
            // Somebody is on the phone.
            main.post(() -> ask(PAUSE, 0));
        }
    }

    @SuppressWarnings("deprecation") // The other way needs a newer system, and does the same.
    private void giveSoundBack() {
        if (hasSound) {
            audio.abandonAudioFocus(this);
        }
        hasSound = false;
        waits = false;
    }

    @Override
    public void onAudioFocusChange(int change) {
        switch (change) {
            case AudioManager.AUDIOFOCUS_LOSS:
                hasSound = false;
                waits = false;
                ask(PAUSE, 0);
                break;
            case AudioManager.AUDIOFOCUS_LOSS_TRANSIENT:
                if ((facts & RUNS) != 0) {
                    waits = true;
                    ask(PAUSE, 0);
                }
                break;
            case AudioManager.AUDIOFOCUS_GAIN:
                if (waits) {
                    waits = false;
                    ask(RESUME, 0);
                }
                break;
            default:
                // Something short is heard at the same time. The system makes this program quieter by itself.
        }
    }

    @Override
    public void onPlay() {
        ask(RESUME, 0);
    }

    @Override
    public void onPause() {
        ask(PAUSE, 0);
    }

    @Override
    public void onStop() {
        ask(STOP, 0);
    }

    @Override
    public void onSkipToNext() {
        ask(NEXT, 0);
    }

    @Override
    public void onSkipToPrevious() {
        ask(PREVIOUS, 0);
    }

    @Override
    public void onSeekTo(long position) {
        ask(SEEK, position / 1000.0);
    }

    @Override
    public void onFastForward() {
        ask(SKIP, 10);
    }

    @Override
    public void onRewind() {
        ask(SKIP, -10);
    }

    /**
     * Keeps the program alive while it plays and its window is gone. Only programs that may play in the background have it in their manifest:
     *
     * <pre>{@code
     * <uses-permission android:name="android.permission.FOREGROUND_SERVICE" />
     * <uses-permission android:name="android.permission.FOREGROUND_SERVICE_MEDIA_PLAYBACK" />
     * <service android:name="dev.mosaic.Media$Keeper" android:exported="false" android:foregroundServiceType="mediaPlayback" />
     * }</pre>
     */
    public static final class Keeper extends Service {
        /** Starts it, if the program has it and the system allows it now. */
        static boolean start() {
            Intent intent = new Intent(app, Keeper.class);
            try {
                app.getPackageManager().getServiceInfo(new ComponentName(app, Keeper.class), 0);
                if (Build.VERSION.SDK_INT >= 26) {
                    // By name, so that this can be compiled for older systems.
                    Context.class.getMethod("startForegroundService", Intent.class).invoke(app, intent);
                } else {
                    app.startService(intent);
                }
                return true;
            } catch (PackageManager.NameNotFoundException | ReflectiveOperationException | RuntimeException error) {
                return false;
            }
        }

        /** Shows the notification of what plays, without which the system would end the program. */
        void raise() {
            Media media = kept;
            try {
                startForeground(media.number, media.notification);
            } catch (RuntimeException error) {
                // The system doesn't allow it now, because nobody looks at the program. It plays as long as the system lets it.
                media.notifications.notify(media.number, media.notification);
            }
        }

        @Override
        public int onStartCommand(Intent intent, int flags, int start) {
            if (kept == null) {
                // It ended before the service began, and yet the system insists on a notification.
                Notification.Builder builder = new Notification.Builder(app).setSmallIcon(android.R.drawable.ic_media_play);
                try {
                    if (Build.VERSION.SDK_INT >= 26) {
                        Notification.Builder.class.getMethod("setChannelId", String.class).invoke(builder, CHANNEL);
                    }
                    startForeground(0x4d6f0000, builder.build());
                } catch (ReflectiveOperationException | RuntimeException error) {
                    // Then it ends without one.
                }
                stopForeground(true);
                stopSelf();
                return START_NOT_STICKY;
            }
            keeper = this;
            raise();
            if ((kept.facts & RUNS) == 0) {
                stopForeground(false);
            }
            return START_NOT_STICKY;
        }

        /** The person has put the program away. What plays goes on, and what doesn't ends. */
        @Override
        public void onTaskRemoved(Intent root) {
            if (kept == null || (kept.facts & RUNS) == 0) {
                stopSelf();
            }
        }

        @Override
        public void onDestroy() {
            if (keeper == this) {
                keeper = null;
            }
        }

        @Override
        public IBinder onBind(Intent intent) {
            return null;
        }
    }
}
