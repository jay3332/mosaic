package mosaic.library;

import android.content.Context;
import android.graphics.Rect;
import android.os.Build;
import android.os.Bundle;
import android.view.InputDevice;
import android.view.MotionEvent;
import android.view.View;
import android.view.accessibility.AccessibilityEvent;
import android.view.accessibility.AccessibilityManager;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityNodeProvider;
import java.util.HashMap;
import java.util.Map;

/**
 * What is in an instance, for TalkBack and everything else that uses programs without looking. The first item of the tree stands for the view itself.
 * Nothing is done for this until somebody asks.
 */
final class Nodes extends AccessibilityNodeProvider {
    // What an item can do, as in `view.h`.
    private static final int PRESS = 1;
    private static final int FOCUS = 2;
    private static final int INCREMENT = 4;
    private static final int DECREMENT = 8;
    private static final int SET_TEXT = 16;
    private static final int SHOW = 32;

    private final MosaicView view;
    private boolean isUsed;

    // The tree: 16 numbers, 7 texts and 7 places for each item. See `mos_java_access` in `java.h`.
    private long[] numbers = {};
    private String[] texts = {};
    private float[] places = {};
    private long focus;
    /** Where an item is in the tree. */
    private final Map<Long, Integer> known = new HashMap<>();
    /** The system knows items by small numbers, which stay the same. */
    private final Map<Long, Integer> names = new HashMap<>();
    private final Map<Integer, Long> items = new HashMap<>();

    /** The item that a screen reader is at, and the one below a finger. */
    private int reader = View.NO_ID;
    private int hovered = View.NO_ID;

    Nodes(MosaicView view) {
        this.view = view;
    }

    private long number(int at, int which) {
        return numbers[at * 16 + which];
    }

    private String text(int at, int which) {
        return texts[at * 7 + which];
    }

    private boolean has(int at, int flag) {
        return (number(at, 15) >> flag & 1) != 0;
    }

    private int name(long item) {
        if (numbers.length > 0 && item == number(0, 0)) {
            return View.NO_ID;
        }
        Integer name = names.get(item);
        if (name == null) {
            name = names.size() + 1;
            names.put(item, name);
            items.put(name, item);
        }
        return name;
    }

    /** Where the item with this name is in the tree, or -1. */
    private int find(int name) {
        if (name == View.NO_ID) {
            return numbers.length > 0 ? 0 : -1;
        }
        Long item = items.get(name);
        Integer at = item == null ? null : known.get(item);
        return at == null ? -1 : at;
    }

    /** Learns what is different after a picture. */
    void follow() {
        if (isUsed) {
            read();
        }
    }

    private void read() {
        isUsed = true;
        Object[] tree = view.instance() == 0 ? null : Native.access(view.instance());
        if (tree == null) {
            return;
        }
        numbers = (long[]) tree[0];
        texts = (String[]) tree[1];
        places = (float[]) tree[2];
        known.clear();
        for (int at = 0; at < numbers.length / 16; at++) {
            known.put(number(at, 0), at);
        }
        long before = focus;
        focus = (Long) tree[3];
        AccessibilityEvent changed = event(AccessibilityEvent.TYPE_WINDOW_CONTENT_CHANGED, View.NO_ID);
        if (changed != null) {
            changed.setContentChangeTypes(AccessibilityEvent.CONTENT_CHANGE_TYPE_SUBTREE);
            send(changed);
        }
        if (focus != before && view.isFocused()) {
            send(event(AccessibilityEvent.TYPE_VIEW_FOCUSED, name(focus)));
        }
        if (tree[4] != null) {
            AccessibilityEvent said = event(AccessibilityEvent.TYPE_ANNOUNCEMENT, View.NO_ID);
            if (said != null) {
                said.getText().add((String) tree[4]);
                send(said);
            }
        }
    }

    private AccessibilityManager manager() {
        return (AccessibilityManager) view.getContext().getSystemService(Context.ACCESSIBILITY_SERVICE);
    }

    @SuppressWarnings("deprecation") // The other way is only there from Android 11 on.
    private AccessibilityEvent event(int type, int name) {
        if (!manager().isEnabled() || view.getParent() == null) {
            return null;
        }
        AccessibilityEvent event = AccessibilityEvent.obtain(type);
        event.setPackageName(view.getContext().getPackageName());
        event.setSource(view, name);
        int at = find(name);
        if (at >= 0) {
            event.setClassName(kind(at));
            event.setEnabled(!has(at, 3));
        }
        return event;
    }

    private void send(AccessibilityEvent event) {
        if (event != null) {
            view.getParent().requestSendAccessibilityEvent(view, event);
        }
    }

    /** The class of Android for a role, from which screen readers know what to say. */
    private String kind(int at) {
        switch (text(at, 0)) {
            case "button":
            case "menu_item":
            case "tab":
                return "android.widget.Button";
            case "checkbox":
                return "android.widget.CheckBox";
            case "switch":
                return "android.widget.Switch";
            case "radio":
                return "android.widget.RadioButton";
            case "radio_group":
                return "android.widget.RadioGroup";
            case "text_field":
            case "search_field":
                return "android.widget.EditText";
            case "slider":
            case "stepper":
                return "android.widget.SeekBar";
            case "progress":
                return "android.widget.ProgressBar";
            case "combo_box":
                return "android.widget.Spinner";
            case "image":
                return "android.widget.ImageView";
            case "text":
            case "heading":
            case "link":
                return "android.widget.TextView";
            case "list":
            case "list_box":
            case "tree":
                return "android.widget.ListView";
            case "table":
                return "android.widget.GridView";
            case "dialog":
            case "alert_dialog":
                return "android.app.Dialog";
            default:
                return "android.view.View";
        }
    }

    private Rect place(int at) {
        float scale = view.scale();
        int[] corner = new int[2];
        view.getLocationOnScreen(corner);
        float x = places[at * 7] * scale + corner[0];
        float y = places[at * 7 + 1] * scale + corner[1];
        return new Rect(
                Math.round(x), Math.round(y), Math.round(x + places[at * 7 + 2] * scale), Math.round(y + places[at * 7 + 3] * scale));
    }

    @Override
    @SuppressWarnings("deprecation") // As for events, and `setChecked` has another form in the newest version only.
    public AccessibilityNodeInfo createAccessibilityNodeInfo(int name) {
        if (!isUsed) {
            read();
        }
        int at = find(name);
        if (name != View.NO_ID && at < 0) {
            return null;
        }
        AccessibilityNodeInfo info = name == View.NO_ID ? AccessibilityNodeInfo.obtain(view) : AccessibilityNodeInfo.obtain(view, name);
        if (name == View.NO_ID) {
            view.onInitializeAccessibilityNodeInfo(info);
        }
        for (int child = 1; at >= 0 && child < numbers.length / 16; child++) {
            if (number(child, 1) == number(at, 0)) {
                info.addChild(view, name(number(child, 0)));
            }
        }
        if (name == View.NO_ID) {
            return info;
        }
        long parent = number(at, 1);
        if (parent == number(0, 0)) {
            info.setParent(view);
        } else {
            info.setParent(view, name(parent));
        }
        info.setPackageName(view.getContext().getPackageName());
        info.setClassName(kind(at));
        Rect place = place(at);
        info.setBoundsInScreen(place);
        info.setVisibleToUser(!place.isEmpty() && view.isShown());
        info.setEnabled(!has(at, 3));
        info.setSelected(has(at, 2));
        describe(info, at);
        act(info, at, name);
        return info;
    }

    /** Its name, value and state. */
    @SuppressWarnings("deprecation")
    private void describe(AccessibilityNodeInfo info, int at) {
        String role = text(at, 0);
        String label = text(at, 1);
        String value = text(at, 2);
        boolean isField = info.getClassName().equals("android.widget.EditText");
        if (isField) {
            info.setText(value);
            info.setEditable(!has(at, 7));
            info.setPassword(has(at, 6));
            info.setMultiLine(has(at, 5));
            if (number(at, 6) >= 0) {
                int size = value.codePointCount(0, value.length());
                info.setTextSelection(
                        value.offsetByCodePoints(0, (int) Math.min(number(at, 6), size)),
                        value.offsetByCodePoints(0, (int) Math.min(number(at, 7), size)));
            }
            String shown = text(at, 4).isEmpty() ? label : text(at, 4);
            if (Build.VERSION.SDK_INT >= 26) {
                info.setHintText(shown);
                info.setShowingHintText(value.isEmpty());
            }
            info.setContentDescription(label.isEmpty() ? null : label);
        } else if (role.equals("text") || role.equals("heading") || role.equals("link")) {
            info.setText(label);
        } else {
            info.setContentDescription(label.isEmpty() ? null : label);
            if (!value.isEmpty()) {
                if (Build.VERSION.SDK_INT >= 30) {
                    info.setStateDescription(value);
                } else {
                    info.setText(value);
                }
            }
        }
        if (Build.VERSION.SDK_INT >= 28) {
            info.setHeading(role.equals("heading"));
            info.setTooltipText(text(at, 3).isEmpty() ? null : text(at, 3));
        }
        if (!text(at, 5).isEmpty()) {
            info.setViewIdResourceName(text(at, 5));
        }
        info.setCheckable(number(at, 11) >= 0);
        info.setChecked(number(at, 11) == 1);
        info.setLiveRegion((int) number(at, 13));
        if (has(at, 0)) {
            info.setRangeInfo(
                    AccessibilityNodeInfo.RangeInfo.obtain(
                            AccessibilityNodeInfo.RangeInfo.RANGE_TYPE_FLOAT, places[at * 7 + 5], places[at * 7 + 6], places[at * 7 + 4]));
        }
    }

    /** What can be done to it. */
    private void act(AccessibilityNodeInfo info, int at, int name) {
        long actions = number(at, 14);
        info.setClickable((actions & PRESS) != 0);
        info.setFocusable((actions & FOCUS) != 0);
        info.setFocused(number(at, 0) == focus && view.isFocused());
        info.setAccessibilityFocused(name == reader);
        info.addAction(
                name == reader
                        ? AccessibilityNodeInfo.AccessibilityAction.ACTION_CLEAR_ACCESSIBILITY_FOCUS
                        : AccessibilityNodeInfo.AccessibilityAction.ACTION_ACCESSIBILITY_FOCUS);
        if ((actions & PRESS) != 0) {
            info.addAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_CLICK);
        }
        if ((actions & FOCUS) != 0) {
            info.addAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_FOCUS);
        }
        if ((actions & INCREMENT) != 0) {
            info.addAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_SCROLL_FORWARD);
        }
        if ((actions & DECREMENT) != 0) {
            info.addAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_SCROLL_BACKWARD);
        }
        if ((actions & SET_TEXT) != 0) {
            info.addAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_SET_TEXT);
        }
        if ((actions & SHOW) != 0) {
            info.addAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_SHOW_ON_SCREEN);
        }
        if (number(at, 12) >= 0) {
            info.addAction(
                    number(at, 12) == 1
                            ? AccessibilityNodeInfo.AccessibilityAction.ACTION_COLLAPSE
                            : AccessibilityNodeInfo.AccessibilityAction.ACTION_EXPAND);
        }
    }

    @Override
    public AccessibilityNodeInfo findFocus(int kind) {
        if (kind == AccessibilityNodeInfo.FOCUS_ACCESSIBILITY) {
            return find(reader) < 0 ? null : createAccessibilityNodeInfo(reader);
        }
        return view.isFocused() && known.containsKey(focus) ? createAccessibilityNodeInfo(name(focus)) : null;
    }

    @Override
    public boolean performAction(int name, int action, Bundle arguments) {
        if (name == View.NO_ID) {
            return view.performAccessibilityAction(action, arguments);
        }
        int at = find(name);
        if (at < 0) {
            return false;
        }
        switch (action) {
            case AccessibilityNodeInfo.ACTION_ACCESSIBILITY_FOCUS:
                if (name == reader) {
                    return false;
                }
                moveReader(name);
                assist(at, SHOW, null);
                return true;
            case AccessibilityNodeInfo.ACTION_CLEAR_ACCESSIBILITY_FOCUS:
                if (name != reader) {
                    return false;
                }
                moveReader(View.NO_ID);
                return true;
            case AccessibilityNodeInfo.ACTION_CLICK:
            case AccessibilityNodeInfo.ACTION_EXPAND:
            case AccessibilityNodeInfo.ACTION_COLLAPSE:
                view.requestFocus();
                boolean isPressed = assist(at, PRESS, null);
                if (isPressed) {
                    send(event(AccessibilityEvent.TYPE_VIEW_CLICKED, name));
                }
                return isPressed;
            case AccessibilityNodeInfo.ACTION_FOCUS:
                view.requestFocus();
                return assist(at, FOCUS, null);
            case AccessibilityNodeInfo.ACTION_SCROLL_FORWARD:
                return assist(at, INCREMENT, null);
            case AccessibilityNodeInfo.ACTION_SCROLL_BACKWARD:
                return assist(at, DECREMENT, null);
            case AccessibilityNodeInfo.ACTION_SET_TEXT:
                CharSequence text =
                        arguments == null ? null : arguments.getCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE);
                return assist(at, SET_TEXT, text == null ? "" : text.toString());
            default:
                return action == android.R.id.accessibilityActionShowOnScreen && assist(at, SHOW, null);
        }
    }

    private boolean assist(int at, int action, String text) {
        Loop.soon();
        return view.instance() != 0 && Native.assist(view.instance(), number(at, 0), action, text);
    }

    private void moveReader(int name) {
        int before = reader;
        reader = name;
        if (before != View.NO_ID) {
            send(event(AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUS_CLEARED, before));
        }
        if (name != View.NO_ID) {
            send(event(AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUSED, name));
        }
    }

    /** Somebody finds out by touch what is on the screen. The place is in dp. */
    boolean hover(MotionEvent e, float x, float y) {
        if (!manager().isTouchExplorationEnabled() || e.isFromSource(InputDevice.SOURCE_MOUSE)) {
            return false;
        }
        if (!isUsed) {
            read();
        }
        int below = View.NO_ID;
        if (e.getActionMasked() != MotionEvent.ACTION_HOVER_EXIT) {
            // Later items are in front of earlier ones, and in them.
            for (int at = numbers.length / 16 - 1; at > 0; at--) {
                float left = places[at * 7];
                float top = places[at * 7 + 1];
                boolean isBelow = x >= left && y >= top && x < left + places[at * 7 + 2] && y < top + places[at * 7 + 3];
                boolean saysSomething = !text(at, 1).isEmpty() || !text(at, 2).isEmpty() || (number(at, 14) & (PRESS | FOCUS)) != 0;
                if (isBelow && saysSomething) {
                    below = name(number(at, 0));
                    break;
                }
            }
        }
        if (below != hovered) {
            int before = hovered;
            hovered = below;
            if (below != View.NO_ID) {
                send(event(AccessibilityEvent.TYPE_VIEW_HOVER_ENTER, below));
            }
            if (before != View.NO_ID) {
                send(event(AccessibilityEvent.TYPE_VIEW_HOVER_EXIT, before));
            }
        }
        return below != View.NO_ID || hovered != View.NO_ID;
    }
}
