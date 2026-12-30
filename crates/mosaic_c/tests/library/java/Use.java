package mosaic.library;

import java.nio.ByteBuffer;
import java.util.Arrays;
import java.util.Collections;

/** Uses everything that a library has for Java. */
final class Use {
    private static long[] numbers;
    private static String[] texts;

    private Use() {}

    private static void say(Object what) {
        System.out.println(what);
    }

    private static void refused(Runnable what) {
        try {
            what.run();
            say("taken");
        } catch (IllegalArgumentException no) {
            say("refused");
        }
    }

    private static void read(MosaicView view) {
        Object[] tree = Native.access(view.instance);
        if (tree != null) {
            numbers = (long[]) tree[0];
            texts = (String[]) tree[1];
        }
    }

    /** The number of the item with this name. */
    private static long item(MosaicView view, String label) {
        read(view);
        for (int i = 0; i < numbers.length / 16; i++) {
            if (texts[i * 7 + 1].startsWith(label) && numbers[i * 16 + 14] != 0) {
                return numbers[i * 16];
            }
        }
        throw new IllegalStateException(label + " isn't in " + Arrays.toString(texts));
    }

    private static void show(MosaicView view, int[] size) {
        Native.resize(view.instance, 320, 240, 2);
        Native.update();
        ByteBuffer pixels = Native.frame(view.instance, size);
        say((pixels == null ? "no" : pixels.capacity()) + " bytes, " + Arrays.toString(size));
    }

    public static void main(String[] none) {
        Native.language("en");
        Native.appearance(false, true, false);

        say(Library.twice("a\u00e4\u20ac\ud83c\udfb5"));
        say(Library.middle(Arrays.asList(1.0, 2.0, 6.0)));
        say(Library.moved(new Place(1, 2, "here"), 0.5));
        say(Library.half(80));
        refused(() -> Library.twice(null));
        say(Library.shown('x', null) + " " + Library.shown('x', "y"));
        say(Library.next(Kind.SONG) + " " + Library.next(Kind.TALK));
        say(Library.sum(Arrays.asList(new Entry("a", Kind.SONG, 3), new Entry("b", Kind.TALK, null)), 4));
        say(Library.best(Arrays.asList("b", "a")) + " " + Library.best(Collections.<String>emptyList()));

        int[] size = new int[2];
        TrackRowView row = new TrackRowView(null).title("Blue").seconds(90).isNew(true).place(new Place(3, 4, "hall"));
        row.onPlayAll(() -> say("play all")).onRate((stars, why, at) -> say(stars + " " + why + " " + at));
        refused(() -> row.volume(101));
        refused(() -> row.title(null));
        row.volume(70).points(Arrays.asList(1.5, 2.5)).note("a\0b");
        show(row, size);
        say(Native.frame(row.instance, size) == null);
        say(Native.assist(row.instance, item(row, "Play"), 1, null));
        Native.assist(row.instance, item(row, "Rate"), 1, null);
        row.onRate((stars, why, at) -> {
            throw new IllegalStateException("of the program");
        });
        Native.assist(row.instance, item(row, "Rate"), 1, null);
        row.onRate(null);
        Native.assist(row.instance, item(row, "Rate"), 1, null);

        FinderView finder = new FinderView(null).onLook(song -> say("look " + song));
        show(finder, size);
        Native.focus(finder.instance, true);
        say(Native.field(finder.instance) == null);
        Native.key(finder.instance, "tab");
        Native.type(finder.instance, "gr\u00fcn");
        Native.replace(finder.instance, 3, 4, "\ud83c\udfb5");
        Native.select(finder.instance, 1, 3);
        Native.update();
        Native.frame(finder.instance, size);
        Object[] field = Native.field(finder.instance);
        say(field[0] + " " + field[1] + " " + Arrays.toString((int[]) field[2]));
        Native.key(finder.instance, "enter");
        say(Native.cursor(finder.instance));
        float[] natural = new float[2];
        Native.natural(finder.instance, natural);
        say(natural[1] > 0);

        ShelfView shelf = new ShelfView(null).names(Arrays.asList("x", "y"));
        shelf.entries(Arrays.asList(new Entry("a", Kind.LIVE_SET, null))).kinds(Arrays.asList(Kind.SONG, Kind.TALK));
        shelf.kind(Kind.TALK).maybe(Kind.SONG).loud(false).limit(5).at(new Place(7, 8, "p")).first(new Entry("f", Kind.SONG, 1));
        shelf.onChosen((names, places, kind, maybe, limit, at, first) ->
                say(names + " " + places + " " + kind + " " + maybe + " " + limit + " " + at + " " + first));
        show(shelf, size);
        Native.assist(shelf.instance, item(shelf, "Choose"), 1, null);
        shelf.maybe(null).loud(null).limit(null).at(null);
        Native.update();
        Native.assist(shelf.instance, item(shelf, "Choose"), 1, null);
        refused(() -> shelf.names(Arrays.asList("x", null)));

        say(new Place(1, 2, "a").equals(new Place(1, 2, "a")) && !new Place(1, 2, "a").equals(new Place(1, 3, "a")));
        row.close();
        finder.close();
        shelf.close();
        Native.update();
        say(Loop.wakes >= 0);
    }
}
