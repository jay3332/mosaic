package dev.mosaic;

import android.text.TextUtils;
import android.view.KeyEvent;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.ExtractedText;
import android.view.inputmethod.ExtractedTextRequest;
import android.view.inputmethod.InputConnection;

/** What an input method sees of the text field with the focus, and does to it. The text itself is in native code. */
final class TextConnection extends BaseInputConnection {
    private final MosaicActivity activity;
    private final MosaicView view;

    TextConnection(MosaicActivity activity, MosaicView view) {
        super(view, true);
        this.activity = activity;
        this.view = view;
    }

    private int start() {
        return Math.max(0, MosaicView.start(activity.fieldRange(false)));
    }

    private int end() {
        return Math.max(0, MosaicView.end(activity.fieldRange(false)));
    }

    @Override
    public CharSequence getTextBeforeCursor(int count, int flags) {
        String text = activity.fieldText();
        int end = Math.min(start(), text.length());
        return text.substring(Math.max(0, end - Math.max(0, count)), end);
    }

    @Override
    public CharSequence getTextAfterCursor(int count, int flags) {
        String text = activity.fieldText();
        int start = Math.min(end(), text.length());
        return text.substring(start, start + Math.min(Math.max(0, count), text.length() - start));
    }

    @Override
    public CharSequence getSelectedText(int flags) {
        String text = activity.fieldText();
        int end = Math.min(end(), text.length());
        int start = Math.min(start(), end);
        return start == end ? null : text.substring(start, end);
    }

    @Override
    public int getCursorCapsMode(int modes) {
        return TextUtils.getCapsMode(activity.fieldText(), start(), modes);
    }

    @Override
    public ExtractedText getExtractedText(ExtractedTextRequest request, int flags) {
        ExtractedText extracted = new ExtractedText();
        extracted.text = activity.fieldText();
        extracted.partialStartOffset = -1;
        extracted.partialEndOffset = -1;
        extracted.selectionStart = start();
        extracted.selectionEnd = end();
        return extracted;
    }

    @Override
    public boolean commitText(CharSequence text, int caret) {
        String string = text.toString();
        if (string.equals("\n")) {
            view.tap(KeyEvent.KEYCODE_ENTER, 0);
        } else {
            activity.commit(string, caret);
        }
        view.onFieldChanged();
        return true;
    }

    @Override
    public boolean setComposingText(CharSequence text, int caret) {
        activity.compose(text.toString(), caret);
        view.onFieldChanged();
        return true;
    }

    @Override
    public boolean setComposingRegion(int start, int end) {
        activity.composeRange(Math.max(0, Math.min(start, end)), Math.max(0, Math.max(start, end)));
        view.onFieldChanged();
        return true;
    }

    @Override
    public boolean finishComposingText() {
        activity.finishComposing();
        view.onFieldChanged();
        return true;
    }

    @Override
    public boolean deleteSurroundingText(int before, int after) {
        activity.deleteAround(Math.max(0, before), Math.max(0, after));
        view.onFieldChanged();
        return true;
    }

    // Android 7 and later call it.
    public boolean deleteSurroundingTextInCodePoints(int before, int after) {
        String text = activity.fieldText();
        int start = Math.min(start(), text.length());
        int end = Math.min(end(), text.length());
        int first = start;
        for (int i = 0; i < before && first > 0; i++) {
            first = text.offsetByCodePoints(first, -1);
        }
        int last = end;
        for (int i = 0; i < after && last < text.length(); i++) {
            last = text.offsetByCodePoints(last, 1);
        }
        return deleteSurroundingText(start - first, last - end);
    }

    @Override
    public boolean setSelection(int start, int end) {
        if (start < 0 || end < 0) {
            return false;
        }
        activity.select(start, end);
        view.onFieldChanged();
        return true;
    }

    @Override
    public boolean beginBatchEdit() {
        return view.onBatch(true);
    }

    @Override
    public boolean endBatchEdit() {
        return view.onBatch(false);
    }

    @Override
    public boolean requestCursorUpdates(int mode) {
        view.followCaret(
                (mode & InputConnection.CURSOR_UPDATE_IMMEDIATE) != 0,
                (mode & InputConnection.CURSOR_UPDATE_MONITOR) != 0);
        return true;
    }

    @Override
    public boolean performEditorAction(int action) {
        view.tap(KeyEvent.KEYCODE_ENTER, 0);
        return true;
    }

    @Override
    public boolean performContextMenuAction(int id) {
        int code;
        switch (id) {
            case android.R.id.selectAll:
                code = KeyEvent.KEYCODE_A;
                break;
            case android.R.id.cut:
                code = KeyEvent.KEYCODE_X;
                break;
            case android.R.id.copy:
                code = KeyEvent.KEYCODE_C;
                break;
            case android.R.id.paste:
                code = KeyEvent.KEYCODE_V;
                break;
            default:
                return false;
        }
        view.tap(code, KeyEvent.META_CTRL_ON | KeyEvent.META_CTRL_LEFT_ON);
        return true;
    }
}
