package dev.mosaic;

import android.app.AlertDialog;
import android.content.Context;
import android.content.DialogInterface;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.location.Location;
import android.location.LocationListener;
import android.location.LocationManager;
import android.os.Build;
import android.os.Bundle;
import java.util.ArrayList;
import java.util.List;

/**
 * Where the device is, from the system itself and without the services of Google.
 *
 * <p>The manifest has to say that the program may ask: {@code <uses-permission android:name="android.permission.ACCESS_COARSE_LOCATION"/>}, and the same with
 * {@code ACCESS_FINE_LOCATION} for one that needs it exactly.
 */
final class Position implements LocationListener, Part {
    /** What the question about the permission is known by. */
    private static final int QUESTION = 0x4c4f;

    // For native code.
    private static final int OK = 0;
    private static final int REFUSED = 1;
    private static final int UNSUPPORTED = 2;
    private static final int UNAVAILABLE = 3;

    private static final String ROUGH = "android.permission.ACCESS_COARSE_LOCATION";
    private static final String EXACT = "android.permission.ACCESS_FINE_LOCATION";
    /** The one that chooses the others by itself, from Android 12 on. */
    private static final String FUSED = "fused";
    /** So many ms a place counts more than a worse one from somebody else. */
    private static final long STAYS = 10000;

    /** Somebody who allows only a rough place isn't asked for more again in this run. */
    private static boolean hasAskedForExact;

    private final MosaicActivity activity;
    private final LocationManager manager;
    /** Who measures now. */
    private final List<String> sources = new ArrayList<>();
    private Location last;

    Position(MosaicActivity activity) {
        this.activity = activity;
        manager = (LocationManager) activity.getSystemService(Context.LOCATION_SERVICE);
    }

    private boolean has(String permission) {
        return activity.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED;
    }

    private boolean isAllowed() {
        return has(ROUGH) || has(EXACT);
    }

    /** Asks the user if that is needed, and says before why, if they have said no once. */
    void ask(final boolean exact, String reason) {
        if (manager == null || manager.getAllProviders().isEmpty()) {
            activity.locationAllowed(UNSUPPORTED);
        } else if (has(EXACT) || has(ROUGH) && (!exact || hasAskedForExact)) {
            activity.locationAllowed(OK);
        } else if (reason.isEmpty() || !activity.shouldShowRequestPermissionRationale(ROUGH)) {
            askSystem(exact);
        } else {
            new AlertDialog.Builder(activity)
                    .setMessage(reason)
                    .setPositiveButton(android.R.string.ok, new DialogInterface.OnClickListener() {
                        @Override
                        public void onClick(DialogInterface dialog, int button) {
                            askSystem(exact);
                        }
                    })
                    .setNegativeButton(android.R.string.cancel, new DialogInterface.OnClickListener() {
                        @Override
                        public void onClick(DialogInterface dialog, int button) {
                            dialog.cancel();
                        }
                    })
                    .setOnCancelListener(new DialogInterface.OnCancelListener() {
                        @Override
                        public void onCancel(DialogInterface dialog) {
                            answer();
                        }
                    })
                    .show();
        }
    }

    private void askSystem(boolean exact) {
        hasAskedForExact |= exact;
        activity.requestPermissions(exact ? new String[] {ROUGH, EXACT} : new String[] {ROUGH}, QUESTION);
    }

    @Override
    public boolean onAnswer(int question) {
        if (question == QUESTION) {
            answer();
        }
        return question == QUESTION;
    }

    @Override
    public void onIntent(Intent intent) {}

    @Override
    public void end() {
        stop();
    }

    /** The user has decided. */
    private void answer() {
        activity.locationAllowed(isAllowed() ? OK : REFUSED);
    }

    /** Measures, or doesn't any more. */
    void locate(boolean on, boolean exact) {
        if (on) {
            start(exact);
        } else {
            stop();
        }
    }

    /** Measures from now on, until {@link #stop}. */
    private void start(boolean exact) {
        stop();
        if (!isAllowed()) {
            activity.located(REFUSED, 0, 0, 0, 0);
            return;
        }
        List<String> all = manager.getAllProviders();
        boolean hasFused = Build.VERSION.SDK_INT >= 31 && all.contains(FUSED);
        if (hasFused) {
            sources.add(FUSED);
        } else if (all.contains(LocationManager.NETWORK_PROVIDER)) {
            sources.add(LocationManager.NETWORK_PROVIDER);
        }
        // The satellites cost the most. Before Android 12 they are only for programs that may know the exact place.
        boolean mayUseGps = all.contains(LocationManager.GPS_PROVIDER) && (has(EXACT) || Build.VERSION.SDK_INT >= 31);
        if (mayUseGps && (exact || sources.isEmpty())) {
            sources.add(LocationManager.GPS_PROVIDER);
        }
        if (sources.isEmpty()) {
            activity.located(UNSUPPORTED, 0, 0, 0, 0);
            return;
        }
        try {
            for (String source : sources) {
                Location known = manager.getLastKnownLocation(source);
                if (known != null) {
                    onLocationChanged(known);
                }
                manager.requestLocationUpdates(source, 1000, 0, this, activity.getMainLooper());
            }
        } catch (SecurityException e) {
            // Taken away in this moment.
            end(REFUSED);
            return;
        }
        endIfOff();
    }

    private void stop() {
        if (!sources.isEmpty()) {
            manager.removeUpdates(this);
        }
        sources.clear();
        last = null;
    }

    private void end(int why) {
        stop();
        activity.located(why, 0, 0, 0, 0);
    }

    /** The user has switched it off for all programs. */
    private void endIfOff() {
        for (String source : sources) {
            if (manager.isProviderEnabled(source)) {
                return;
            }
        }
        if (!sources.isEmpty()) {
            end(UNAVAILABLE);
        }
    }

    @Override
    public void onLocationChanged(Location now) {
        if (sources.isEmpty()) {
            return;
        }
        if (last != null
                && !now.getProvider().equals(last.getProvider())
                && now.getAccuracy() > last.getAccuracy()
                && now.getTime() - last.getTime() < STAYS) {
            return;
        }
        last = now;
        double accuracy = now.hasAccuracy() ? now.getAccuracy() : -1;
        activity.located(OK, now.getLatitude(), now.getLongitude(), accuracy, now.getTime());
    }

    @Override
    public void onProviderDisabled(String source) {
        endIfOff();
    }

    @Override
    public void onProviderEnabled(String source) {}

    /** Older systems call this, and end the program if it isn't there. */
    @Override
    @SuppressWarnings("deprecation")
    public void onStatusChanged(String source, int status, Bundle more) {}
}
