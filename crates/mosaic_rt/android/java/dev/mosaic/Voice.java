package dev.mosaic;

import android.speech.tts.TextToSpeech;
import android.speech.tts.UtteranceProgressListener;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

/** Texts that are read aloud. Only in programs that do so. */
final class Voice {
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

    private Voice() {}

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
            voice = new TextToSpeech(Services.app, how -> started = how);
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
        synchronized (Voice.class) {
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
}
