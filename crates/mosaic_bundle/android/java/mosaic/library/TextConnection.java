package mosaic.library;

import android.text.TextUtils;
import android.view.KeyEvent;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.ExtractedText;
import android.view.inputmethod.ExtractedTextRequest;

/**
 * What an input method sees of the text field with the focus, and does to it.
 *
 * <p>What it is still working on is in the text already, as in the fields of Android: such a text is written over again until it is done. So there is
 * nothing in the library that would have to be told apart from the rest, and a word that was there before can be taken up again.
 */
final class TextConnection extends BaseInputConnection {
    private final MosaicView view;
    /** The part of the text that it is still working on, or -1. */
    private int from = -1;
    private int to = -1;
    /** How many characters of that are in a field that doesn't tell its text. */
    private int secret;
    /** It doesn't want to hear of every step. */
    private int batch;
    private boolean isWriting;

    TextConnection(MosaicView view) {
        super(view, true);
        this.view = view;
    }

    /** Whether the text changes because of this. */
    boolean isWriting() {
        return isWriting;
    }

    void tell() {
        MosaicView.Field field = view.field();
        if (batch == 0 && field != null) {
            view.tell(start(field), end(field), from, to);
        }
    }

    private static int start(MosaicView.Field field) {
        return Math.min(field.from, field.to);
    }

    private static int end(MosaicView.Field field) {
        return Math.max(field.from, field.to);
    }

    /** Does something to the field, and learns what has become of it. */
    private boolean write(Runnable act) {
        if (view.field() == null || view.instance() == 0) {
            return false;
        }
        isWriting = true;
        try {
            act.run();
            if (view.instance() != 0) {
                view.draw();
            }
        } finally {
            isWriting = false;
        }
        Loop.soon();
        return true;
    }

    /** Writes over the selection, or over what it was working on. `stays` is whether it goes on with that. */
    private boolean put(CharSequence given, int caret, boolean stays) {
        MosaicView.Field field = view.field();
        if (field == null) {
            return false;
        }
        String text = given.toString();
        if (field.isSecret()) {
            int before = secret;
            secret = stays ? text.codePointCount(0, text.length()) : 0;
            return write(() -> {
                erase(before);
                if (!text.isEmpty()) {
                    Native.type(view.instance(), text);
                }
            });
        }
        int first = from >= 0 ? from : start(field);
        int last = from >= 0 ? to : end(field);
        int next = first + text.length();
        from = -1;
        to = -1;
        if (stays && !text.isEmpty()) {
            from = first;
            to = next;
        }
        write(() -> {
            Native.replace(view.instance(), field.points(first), field.points(last), text);
        });
        MosaicView.Field now = view.field();
        if (now == null || !now.text.startsWith(text, first)) {
            // The program has made something else of it.
            finishComposingText();
        } else if (caret != 1) {
            int place = caret > 0 ? next + caret - 1 : first + caret;
            setSelection(Math.max(0, place), Math.max(0, place));
        }
        return true;
    }

    private void erase(int count) {
        for (int i = 0; i < count; i++) {
            view.press("backspace", 0);
        }
    }

    @Override
    public boolean commitText(CharSequence text, int caret) {
        if (text.toString().equals("\n")) {
            finishComposingText();
            return write(() -> view.press("enter", 0));
        }
        return put(text, caret, false);
    }

    @Override
    public boolean setComposingText(CharSequence text, int caret) {
        return put(text, caret, true);
    }

    @Override
    public boolean setComposingRegion(int start, int end) {
        MosaicView.Field field = view.field();
        if (field == null || field.isSecret()) {
            return false;
        }
        int size = field.text.length();
        from = Math.max(0, Math.min(Math.min(start, end), size));
        to = Math.max(0, Math.min(Math.max(start, end), size));
        if (from == to) {
            from = -1;
            to = -1;
        }
        tell();
        return true;
    }

    @Override
    public boolean finishComposingText() {
        from = -1;
        to = -1;
        secret = 0;
        // It is also called when the field has gone.
        tell();
        return true;
    }

    @Override
    public boolean deleteSurroundingText(int before, int after) {
        MosaicView.Field field = view.field();
        if (field == null) {
            return false;
        }
        if (field.isSecret()) {
            return write(() -> erase(before));
        }
        int first = from >= 0 ? Math.min(from, start(field)) : start(field);
        int last = from >= 0 ? Math.max(to, end(field)) : end(field);
        int begin = Math.max(0, first - Math.max(0, before));
        int end = Math.min(field.text.length(), last + Math.max(0, after));
        if (from >= 0) {
            from -= first - begin;
            to -= first - begin;
        }
        return write(() -> {
            // What is behind goes first, because it doesn't move what is before.
            if (end > last) {
                Native.replace(view.instance(), field.points(last), field.points(end), "");
            }
            if (first > begin) {
                Native.replace(view.instance(), field.points(begin), field.points(first), "");
            }
            int moved = field.points(first) - field.points(begin);
            Native.select(view.instance(), field.points(field.from) - moved, field.points(field.to) - moved);
        });
    }

    @Override
    public boolean deleteSurroundingTextInCodePoints(int before, int after) {
        MosaicView.Field field = view.field();
        if (field == null) {
            return false;
        }
        int start = start(field);
        int end = end(field);
        int most = field.text.codePointCount(end, field.text.length());
        int first = field.text.offsetByCodePoints(start, -Math.min(before, field.points(start)));
        int last = field.text.offsetByCodePoints(end, Math.min(after, most));
        return deleteSurroundingText(field.isSecret() ? before : start - first, last - end);
    }

    @Override
    public boolean setSelection(int start, int end) {
        MosaicView.Field field = view.field();
        if (field == null || start < 0 || end < 0) {
            return false;
        }
        return write(() -> Native.select(view.instance(), field.points(start), field.points(end)));
    }

    @Override
    public CharSequence getTextBeforeCursor(int count, int flags) {
        MosaicView.Field field = view.field();
        return field == null ? "" : field.text.substring(Math.max(0, start(field) - Math.max(0, count)), start(field));
    }

    @Override
    public CharSequence getTextAfterCursor(int count, int flags) {
        MosaicView.Field field = view.field();
        if (field == null) {
            return "";
        }
        int start = end(field);
        return field.text.substring(start, start + Math.min(Math.max(0, count), field.text.length() - start));
    }

    @Override
    public CharSequence getSelectedText(int flags) {
        MosaicView.Field field = view.field();
        return field == null || field.from == field.to ? null : field.text.substring(start(field), end(field));
    }

    @Override
    public int getCursorCapsMode(int modes) {
        MosaicView.Field field = view.field();
        return field == null ? 0 : TextUtils.getCapsMode(field.text, start(field), modes);
    }

    @Override
    public ExtractedText getExtractedText(ExtractedTextRequest request, int flags) {
        MosaicView.Field field = view.field();
        if (field == null) {
            return null;
        }
        ExtractedText extracted = new ExtractedText();
        extracted.text = field.text;
        extracted.partialStartOffset = -1;
        extracted.partialEndOffset = -1;
        extracted.selectionStart = start(field);
        extracted.selectionEnd = end(field);
        return extracted;
    }

    @Override
    public boolean beginBatchEdit() {
        batch++;
        return true;
    }

    @Override
    public boolean endBatchEdit() {
        batch = Math.max(0, batch - 1);
        tell();
        return batch > 0;
    }

    @Override
    public boolean requestCursorUpdates(int mode) {
        return false;
    }

    @Override
    public boolean performEditorAction(int action) {
        return write(() -> view.press("enter", 0));
    }

    @Override
    public boolean performContextMenuAction(int id) {
        String key;
        if (id == android.R.id.selectAll) {
            key = "a";
        } else if (id == android.R.id.cut) {
            key = "x";
        } else if (id == android.R.id.copy) {
            key = "c";
        } else if (id == android.R.id.paste) {
            key = "v";
        } else {
            return false;
        }
        return write(() -> view.press(key, KeyEvent.META_CTRL_ON));
    }
}
