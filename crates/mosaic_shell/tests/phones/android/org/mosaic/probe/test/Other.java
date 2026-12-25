package org.mosaic.probe.test;

import android.app.Activity;

/** Another program for the user, which can use the clipboard because it is in front. */
public final class Other extends Activity {
    volatile boolean isFocused;

    @Override
    public void onWindowFocusChanged(boolean on) {
        isFocused = on;
    }
}
