package dev.mosaic;

import android.app.Activity;
import android.app.AlertDialog;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicBoolean;

/** Asks for the microphone and the camera. Only in programs that use one of them. */
final class Devices {
    private Devices() {}

    /** Waits for the answer. A program that doesn't name the permission in its manifest gets a no, without a question. */
    static boolean askToRecord(String reason) throws InterruptedException {
        return ask(android.Manifest.permission.RECORD_AUDIO, reason);
    }

    static boolean askToSee(String reason) throws InterruptedException {
        return ask(android.Manifest.permission.CAMERA, reason);
    }

    /** By how many quarters the screen is turned. */
    @SuppressWarnings("deprecation") // There is no other way on older systems.
    static int turned() {
        Activity current = Services.activity();
        return current == null ? 0 : current.getWindowManager().getDefaultDisplay().getRotation();
    }

    /** Somebody who has said no once reads the reason first, if there is one. */
    private static boolean ask(String permission, String reason) throws InterruptedException {
        Activity current = Services.activity();
        boolean isOpen = current != null && !Services.may(permission);
        if (isOpen && !reason.isEmpty() && current.shouldShowRequestPermissionRationale(permission) && !agrees(current, reason)) {
            return false;
        }
        return Services.ask(permission);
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
}
