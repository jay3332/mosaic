package mosaic.library;

import java.util.Arrays;
import java.util.Collections;
import java.util.List;

/** A struct of the library. Two with the same fields are equal. */
abstract class Struct {
    /** The fields, in their order. */
    abstract Object[] array();

    /** A value as the library takes it: see `java.h`. */
    static Object given(Object value) {
        if (value instanceof Enum) {
            return ((Enum<?>) value).ordinal();
        }
        if (value instanceof Struct) {
            return all(((Struct) value).array());
        }
        if (value instanceof List) {
            return all(((List<?>) value).toArray());
        }
        return value;
    }

    static Object[] all(Object[] values) {
        // It may be an array of something else, which can't have the new values.
        Object[] all = new Object[values.length];
        for (int i = 0; i < all.length; i++) {
            all[i] = given(values[i]);
        }
        return all;
    }

    /** A list of numbers, bools or texts, which are the same on both sides. */
    @SuppressWarnings("unchecked")
    static <T> T plain(Object from) {
        return (T) Collections.unmodifiableList(Arrays.asList((Object[]) from));
    }

    @Override
    public boolean equals(Object other) {
        return other != null && other.getClass() == getClass() && Arrays.equals(array(), ((Struct) other).array());
    }

    @Override
    public int hashCode() {
        return Arrays.hashCode(array());
    }

    @Override
    public String toString() {
        return getClass().getSimpleName() + Arrays.toString(array());
    }
}
