package mosaic.library;

import android.content.Context;
import android.util.AttributeSet;

/** In place of the one that is a `View` of Android. */
public abstract class MosaicView {
    final long instance;
    private final int component;

    MosaicView(Context context, AttributeSet attributes, int component) {
        this.component = component;
        instance = Native.make(component);
        Loop.views.put(instance, this);
    }

    void set(int property, Object value) {
        if (!Native.set(instance, property, Struct.given(value))) {
            throw new IllegalArgumentException("the property can't be " + value);
        }
    }

    void hear(int event, Object[] values) {}

    static Object call(int function, Object[] values) {
        return Native.call(function, Struct.all(values));
    }

    void close() {
        Loop.views.remove(instance);
        Native.free(component, instance);
    }
}
