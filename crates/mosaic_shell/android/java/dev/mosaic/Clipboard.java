package dev.mosaic;

import android.content.ClipData;
import android.content.ClipDescription;
import android.content.ClipboardManager;
import android.content.ContentProvider;
import android.content.ContentResolver;
import android.content.ContentValues;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageInfo;
import android.content.pm.ProviderInfo;
import android.content.res.AssetFileDescriptor;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.CancellationSignal;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;
import android.text.Html;
import android.util.Log;
import android.webkit.MimeTypeMap;
import java.io.File;
import java.io.FileNotFoundException;
import java.io.IOException;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.atomic.AtomicInteger;

/**
 * The clipboard in several forms at once, for programs that ask for it. Text and HTML are on it as they are. Everything else has an address there, and
 * whoever pastes it asks this provider for it, which has it made then. The provider has to be in the manifest of the package, and nobody can use it without
 * having been given an address:
 *
 * <pre>{@code
 * <provider android:name="dev.mosaic.Clipboard" android:authorities="org.example.program.clipboard"
 *     android:exported="false" android:grantUriPermissions="true" />
 * }</pre>
 *
 * <p>The authority is the name of the package with {@code .clipboard} behind it. Without the provider there are only text and HTML.
 */
public final class Clipboard extends ContentProvider {
    /** What is there now. Nothing in it changes. */
    private static final class Copy {
        final int number;
        final String[] types;
        final String[] files;

        Copy(int number, String[] types, String[] files) {
            this.number = number;
            this.types = types;
            this.files = files;
        }
    }

    /** More at the same time are refused. */
    private static final int MOST_READERS = 64;

    private static volatile Copy copy;
    private static final AtomicInteger readers = new AtomicInteger();

    /** Writes the content with this type, which may have to be made first. False if there is none. */
    private static native boolean write(int number, int index, int descriptor);

    private static ClipboardManager board(Context context) {
        return (ClipboardManager) context.getSystemService(Context.CLIPBOARD_SERVICE);
    }

    private static String authority(Context context) {
        return context.getPackageName() + ".clipboard";
    }

    // What Rust calls, on any thread.

    /**
     * Puts all of this there. {@code types} are the names of what is made later, and {@code mark} is one more, by which this program knows its own. Text and
     * HTML may be null.
     */
    static void offer(Context context, int number, String mark, String text, String html, String[] types, String[] files) {
        String authority = authority(context);
        if (types.length + files.length > 0 && context.getPackageManager().resolveContentProvider(authority, 0) == null) {
            Log.e("mosaic", "only text and HTML are copied, because the manifest has no provider " + authority);
            types = new String[0];
            files = new String[0];
        }
        List<String> all = new ArrayList<>();
        if (html != null) {
            all.add(ClipDescription.MIMETYPE_TEXT_HTML);
            // The system wants text for programs that know nothing else.
            text = text == null ? Html.fromHtml(html).toString() : text;
        }
        if (text != null) {
            all.add(ClipDescription.MIMETYPE_TEXT_PLAIN);
        }
        List<ClipData.Item> items = new ArrayList<>();
        Uri base = new Uri.Builder().scheme(ContentResolver.SCHEME_CONTENT).authority(authority).appendPath("" + number).build();
        if (text != null || types.length > 0) {
            // Most programs only look at the first item, so everything that isn't a file is in it.
            items.add(new ClipData.Item(text, html, null, types.length > 0 ? base : null));
        }
        for (String type : types) {
            all.add(type);
        }
        for (int i = 0; i < files.length; i++) {
            String name = new File(files[i]).getName();
            items.add(new ClipData.Item(base.buildUpon().appendPath("" + i).appendPath(name).build()));
            String type = typeOf(name);
            if (!all.contains(type)) {
                all.add(type);
            }
        }
        if (files.length > 0) {
            all.add(ClipDescription.MIMETYPE_TEXT_URILIST);
        }
        if (items.isEmpty()) {
            return;
        }
        all.add(mark);
        copy = new Copy(number, types, files);
        ClipData data = new ClipData("", all.toArray(new String[0]), items.get(0));
        for (ClipData.Item item : items.subList(1, items.size())) {
            data.addItem(item);
        }
        board(context).setPrimaryClip(data);
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O && types.length + files.length > 0) {
            grant(context, items);
        }
    }

    /**
     * Before Android 8 the system gives those who paste the addresses, but no right to use them. Everybody gets it from us, as everybody can read the text on
     * the clipboard there. An address leads to nothing after the next copy.
     */
    private static void grant(final Context context, final List<ClipData.Item> items) {
        new Thread("clipboard") {
            @Override
            public void run() {
                for (PackageInfo other : context.getPackageManager().getInstalledPackages(0)) {
                    for (ClipData.Item item : items) {
                        if (item.getUri() != null) {
                            context.grantUriPermission(other.packageName, item.getUri(), Intent.FLAG_GRANT_READ_URI_PERMISSION);
                        }
                    }
                }
            }
        }.start();
    }

    /** The names of all types that are there. The system tells the user nothing about this question. */
    static String[] types(Context context) {
        ClipDescription description = board(context).getPrimaryClipDescription();
        String[] types = new String[description == null ? 0 : description.getMimeTypeCount()];
        for (int i = 0; i < types.length; i++) {
            types[i] = description.getMimeType(i);
        }
        return types;
    }

    private static List<ClipData.Item> items(Context context) {
        List<ClipData.Item> items = new ArrayList<>();
        ClipData data = board(context).getPrimaryClip();
        for (int i = 0; data != null && i < data.getItemCount(); i++) {
            items.add(data.getItemAt(i));
        }
        return items;
    }

    /** Text or HTML, or null. */
    static String text(Context context, boolean html) {
        for (ClipData.Item item : items(context)) {
            CharSequence text = html ? item.getHtmlText() : item.getText();
            if (text != null) {
                return text.toString();
            }
        }
        return null;
    }

    /** Copies of the files, in the cache folder. */
    static String[] files(Context context) {
        List<Uri> addresses = new ArrayList<>();
        for (ClipData.Item item : items(context)) {
            if (isOfOthers(context, item.getUri())) {
                addresses.add(item.getUri());
            }
        }
        return Files.copyNow(context, addresses.toArray(new Uri[0]));
    }

    /** Something to read the content with this type from: the number of a descriptor, which now belongs to the caller, where it starts, and its length or -1. */
    static long[] open(Context context, String type) {
        for (ClipData.Item item : items(context)) {
            Uri address = item.getUri();
            if (!isOfOthers(context, address)) {
                continue;
            }
            try {
                AssetFileDescriptor found =
                        context.getContentResolver().openTypedAssetFileDescriptor(address, type, null, new CancellationSignal());
                if (found != null) {
                    return new long[] {found.getParcelFileDescriptor().detachFd(), found.getStartOffset(), found.getLength()};
                }
            } catch (IOException | RuntimeException e) {
                // Another item may have it. Other programs may do anything.
            }
        }
        return null;
    }

    /** Whether it is the address of something that another program gives. One that leads to files of this program was made to steal them. */
    private static boolean isOfOthers(Context context, Uri address) {
        if (address == null || !ContentResolver.SCHEME_CONTENT.equals(address.getScheme()) || address.getAuthority() == null) {
            return false;
        }
        // In front of the authority there may be the number of a user.
        String authority = address.getAuthority().substring(address.getAuthority().lastIndexOf('@') + 1);
        ProviderInfo provider = context.getPackageManager().resolveContentProvider(authority, 0);
        return provider == null || !provider.packageName.equals(context.getPackageName());
    }

    // What other programs call, through the system.

    @Override
    public boolean onCreate() {
        return true;
    }

    /** What is there, if this address is about it. */
    private static Copy at(Uri address) throws FileNotFoundException {
        Copy now = copy;
        List<String> path = address.getPathSegments();
        if (now == null || path.isEmpty() || !path.get(0).equals("" + now.number)) {
            throw new FileNotFoundException("something else has been copied since");
        }
        return now;
    }

    /** The file of this address, or null if it isn't about one. */
    private static File file(Uri address) throws FileNotFoundException {
        Copy now = at(address);
        List<String> path = address.getPathSegments();
        if (path.size() < 2) {
            return null;
        }
        try {
            return new File(now.files[Integer.parseInt(path.get(1))]);
        } catch (NumberFormatException | ArrayIndexOutOfBoundsException e) {
            throw new FileNotFoundException("there is no such file");
        }
    }

    private static String typeOf(String name) {
        String extension = name.substring(name.lastIndexOf('.') + 1).toLowerCase(java.util.Locale.ROOT);
        String type = MimeTypeMap.getSingleton().getMimeTypeFromExtension(extension);
        return type == null ? "application/octet-stream" : type;
    }

    private static boolean fits(String type, String wanted) {
        return type.equals(wanted) || ClipDescription.compareMimeTypes(type, wanted);
    }

    @Override
    public String getType(Uri address) {
        String[] types = getStreamTypes(address, "*/*");
        return types == null ? null : types[0];
    }

    @Override
    public String[] getStreamTypes(Uri address, String wanted) {
        List<String> types = new ArrayList<>();
        try {
            File file = file(address);
            for (String type : file == null ? at(address).types : new String[] {typeOf(file.getName())}) {
                if (wanted.equals("*/*") || fits(type, wanted)) {
                    types.add(type);
                }
            }
        } catch (FileNotFoundException e) {
            // Then there are none.
        }
        return types.isEmpty() ? null : types.toArray(new String[0]);
    }

    @Override
    public ParcelFileDescriptor openFile(Uri address, String mode) throws FileNotFoundException {
        if (!mode.equals("r")) {
            throw new FileNotFoundException("this can only be read");
        }
        File file = file(address);
        return file == null ? pipe(at(address).number, 0) : ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY);
    }

    @Override
    public AssetFileDescriptor openTypedAssetFile(Uri address, String wanted, Bundle options) throws FileNotFoundException {
        if (file(address) != null) {
            return super.openTypedAssetFile(address, wanted, options);
        }
        Copy now = at(address);
        for (int i = 0; i < now.types.length; i++) {
            if (wanted.equals("*/*") || fits(now.types[i], wanted)) {
                return new AssetFileDescriptor(pipe(now.number, i), 0, AssetFileDescriptor.UNKNOWN_LENGTH);
            }
        }
        throw new FileNotFoundException("not as " + wanted);
    }

    /** One end of a pipe, into which a thread writes what is made now. */
    private static ParcelFileDescriptor pipe(final int number, final int index) throws FileNotFoundException {
        if (readers.incrementAndGet() > MOST_READERS) {
            readers.decrementAndGet();
            throw new FileNotFoundException("too many programs are reading");
        }
        final ParcelFileDescriptor[] pipe;
        try {
            pipe = ParcelFileDescriptor.createReliablePipe();
        } catch (IOException e) {
            readers.decrementAndGet();
            throw new FileNotFoundException(e.toString());
        }
        new Thread("clipboard") {
            @Override
            public void run() {
                try {
                    if (write(number, index, pipe[1].getFd())) {
                        pipe[1].close();
                    } else {
                        pipe[1].closeWithError("there is nothing");
                    }
                } catch (IOException e) {
                    // The other program is gone.
                } finally {
                    readers.decrementAndGet();
                }
            }
        }.start();
        return pipe[0];
    }

    /** The name and the size of a file. */
    @Override
    public Cursor query(Uri address, String[] columns, String selection, String[] arguments, String order) {
        columns = columns == null ? new String[] {OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE} : columns;
        MatrixCursor cursor = new MatrixCursor(columns, 1);
        try {
            File file = file(address);
            Object[] row = new Object[columns.length];
            for (int i = 0; file != null && i < columns.length; i++) {
                if (columns[i].equals(OpenableColumns.DISPLAY_NAME)) {
                    row[i] = file.getName();
                } else if (columns[i].equals(OpenableColumns.SIZE)) {
                    row[i] = file.length();
                }
            }
            if (file != null) {
                cursor.addRow(row);
            }
        } catch (FileNotFoundException e) {
            // Then there are none.
        }
        return cursor;
    }

    @Override
    public Uri insert(Uri address, ContentValues values) {
        throw new UnsupportedOperationException();
    }

    @Override
    public int delete(Uri address, String selection, String[] arguments) {
        throw new UnsupportedOperationException();
    }

    @Override
    public int update(Uri address, ContentValues values, String selection, String[] arguments) {
        throw new UnsupportedOperationException();
    }
}
