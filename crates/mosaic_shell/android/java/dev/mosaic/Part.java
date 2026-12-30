package dev.mosaic;

import android.content.Intent;

/** Something that only some programs have, such as notifications. The activity makes it when native code first asks for it: {@link MosaicActivity#part}. */
interface Part {
    /** The user has decided about a permission. False when the question was another one. */
    boolean onAnswer(int question);

    /** Somebody clicked a notification of this program. */
    void onIntent(Intent intent);

    /** The activity is gone. */
    void end();
}
