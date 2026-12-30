package dev.mosaic;

import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.Context;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.os.FileObserver;
import android.os.Handler;
import android.os.Looper;
import android.provider.OpenableColumns;
import android.util.Log;
import android.webkit.MimeTypeMap;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.ArrayList;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Set;

/**
 * Files of other programs. Here they have addresses instead of paths, so the program gets copies in its cache folder, and what it saves there is
 * copied to where the user wanted it.
 */
final class Files {
    /** Told on the main thread when copies are there. */
    interface Done {
        void done(String[] paths);
    }

    /** Requests of the program start here, so that they don't mix with others. */
    private static final int FIRST = 0x4d00;

    /** Files that are being saved. They are watched as long as the process lives. */
    private static final List<FileObserver> SAVED = new ArrayList<>();

    private final MosaicActivity activity;
    private final Handler main = new Handler(Looper.getMainLooper());
    /** What a dialog is for: the number of the program's request, and the name to save under or null. */
    private final List<Object[]> waiting = new ArrayList<>();

    Files(MosaicActivity activity) {
        this.activity = activity;
    }

    /** Shows a dialog of the system. False if there is none. */
    boolean choose(int request, boolean save, boolean many, String[] extensions, String name) {
        Intent intent = new Intent(save ? Intent.ACTION_CREATE_DOCUMENT : Intent.ACTION_OPEN_DOCUMENT);
        intent.addCategory(Intent.CATEGORY_OPENABLE);
        Set<String> types = new LinkedHashSet<>();
        for (String extension : extensions) {
            String type = MimeTypeMap.getSingleton().getMimeTypeFromExtension(extension);
            types.add(type == null ? "application/octet-stream" : type);
        }
        intent.setType(types.size() == 1 ? types.iterator().next() : "*/*");
        if (types.size() > 1) {
            intent.putExtra(Intent.EXTRA_MIME_TYPES, types.toArray(new String[0]));
        }
        String title = name.isEmpty() ? "Untitled" : name.replace('/', '-');
        if (save) {
            intent.putExtra(Intent.EXTRA_TITLE, title);
        } else {
            intent.putExtra(Intent.EXTRA_ALLOW_MULTIPLE, many);
        }
        waiting.add(new Object[] {request, save ? title : null});
        try {
            activity.startActivityForResult(intent, FIRST + waiting.size() - 1);
        } catch (ActivityNotFoundException e) {
            waiting.remove(waiting.size() - 1);
            return false;
        }
        return true;
    }

    /** An activity has ended, with data unless the user gave up. False if it isn't a dialog of ours. */
    boolean onResult(int code, Intent data) {
        int index = code - FIRST;
        if (index < 0 || index >= waiting.size() || waiting.get(index) == null) {
            return false;
        }
        Object[] what = waiting.set(index, null);
        final int request = (Integer) what[0];
        String saveAs = (String) what[1];
        List<Uri> addresses = new ArrayList<>();
        ClipData several = data == null ? null : data.getClipData();
        for (int i = 0; several != null && i < several.getItemCount(); i++) {
            addresses.add(several.getItemAt(i).getUri());
        }
        if (addresses.isEmpty() && data != null && data.getData() != null) {
            addresses.add(data.getData());
        }
        if (addresses.isEmpty()) {
            activity.chosen(request, new String[0]);
        } else if (saveAs != null) {
            activity.chosen(request, saveTo(addresses.get(0), saveAs));
        } else {
            copy(addresses.toArray(new Uri[0]), new Done() {
                @Override
                public void done(String[] paths) {
                    activity.chosen(request, paths);
                }
            });
        }
        return true;
    }

    /** A new folder, so that names don't collide. */
    private static File folder(Context context) throws IOException {
        File folder = File.createTempFile("files", "", context.getCacheDir());
        if (!folder.delete() || !folder.mkdir()) {
            throw new IOException("no folder for copies");
        }
        return folder;
    }

    /** A file that is copied to an address whenever the program has written it, or put another one in its place. */
    private String[] saveTo(final Uri address, final String name) {
        final Context context = activity.getApplicationContext();
        final File file;
        try {
            file = new File(folder(context), name);
            new FileOutputStream(file).close();
        } catch (IOException e) {
            return new String[0];
        }
        FileObserver observer =
                new FileObserver(file.getParent(), FileObserver.CLOSE_WRITE | FileObserver.MOVED_TO) {
                    @Override
                    public void onEvent(int event, String path) {
                        if (!name.equals(path)) {
                            return;
                        }
                        // "wt" also cuts off what was there before.
                        try (InputStream in = new FileInputStream(file);
                                OutputStream out = context.getContentResolver().openOutputStream(address, "wt")) {
                            pour(in, out);
                        } catch (IOException | SecurityException e) {
                            Log.e("mosaic", "can't save to " + address, e);
                        }
                    }
                };
        observer.startWatching();
        SAVED.add(observer);
        return new String[] {file.getPath()};
    }

    /** Copies files into the cache in the background. Those that can't be read are left out. */
    void copy(final Uri[] addresses, final Done done) {
        final Context context = activity.getApplicationContext();
        new Thread("copy") {
            @Override
            public void run() {
                final String[] paths = copyNow(context, addresses);
                main.post(new Runnable() {
                    @Override
                    public void run() {
                        if (!activity.isDestroyed()) {
                            done.done(paths);
                        }
                    }
                });
            }
        }.start();
    }

    /** The same on this thread, which waits for the other program. */
    static String[] copyNow(Context context, Uri[] addresses) {
        List<String> paths = new ArrayList<>();
        for (Uri address : addresses) {
            try {
                File file = new File(folder(context), nameOf(context, address));
                try (InputStream in = context.getContentResolver().openInputStream(address);
                        OutputStream out = new FileOutputStream(file)) {
                    pour(in, out);
                }
                paths.add(file.getPath());
            } catch (IOException | SecurityException e) {
                Log.e("mosaic", "can't read " + address, e);
            }
        }
        return paths.toArray(new String[0]);
    }

    private static void pour(InputStream in, OutputStream out) throws IOException {
        if (in == null || out == null) {
            throw new IOException("the other program doesn't answer");
        }
        byte[] buffer = new byte[1 << 16];
        for (int n = in.read(buffer); n > 0; n = in.read(buffer)) {
            out.write(buffer, 0, n);
        }
    }

    /** The name that a file has for the user. */
    private static String nameOf(Context context, Uri address) {
        String name = null;
        try (Cursor cursor = context.getContentResolver().query(address, null, null, null, null)) {
            if (cursor != null && cursor.moveToFirst()) {
                int column = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME);
                name = column < 0 ? null : cursor.getString(column);
            }
        } catch (RuntimeException e) {
            // Other programs may do anything. The address has to do then.
        }
        if (name == null) {
            name = address.getLastPathSegment();
        }
        // It comes from another program, and mustn't lead out of the folder.
        name = name == null ? "" : name.replace('/', '-').replace('\0', '-');
        return name.isEmpty() || name.equals(".") || name.equals("..") ? "file" : name;
    }
}
