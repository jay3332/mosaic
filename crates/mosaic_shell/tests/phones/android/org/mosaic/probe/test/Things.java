package org.mosaic.probe.test;

import android.content.ClipDescription;
import android.content.ContentProvider;
import android.content.ContentValues;
import android.content.res.AssetFileDescriptor;
import android.database.Cursor;
import android.net.Uri;
import android.os.Bundle;
import android.os.ParcelFileDescriptor;
import java.io.FileNotFoundException;
import java.io.IOException;
import java.io.OutputStream;

/** What the other program has copied, each with an address of its own. Some of it is meant to do harm. */
public final class Things extends ContentProvider {
    /** A picture. */
    static volatile byte[] png;

    static Uri address(String name) {
        return Uri.parse("content://org.mosaic.probe.test.things/" + name);
    }

    @Override
    public boolean onCreate() {
        return true;
    }

    @Override
    public String getType(Uri address) {
        return address.getPath().contains("own") ? "application/x-own" : "image/png";
    }

    @Override
    public AssetFileDescriptor openTypedAssetFile(Uri address, String wanted, Bundle options) throws FileNotFoundException {
        if (!ClipDescription.compareMimeTypes(getType(address), wanted)) {
            throw new FileNotFoundException("not as " + wanted);
        }
        return openAssetFile(address, "r");
    }

    @Override
    public ParcelFileDescriptor openFile(Uri address, String mode) throws FileNotFoundException {
        final String name = address.getLastPathSegment();
        final ParcelFileDescriptor[] pipe;
        try {
            pipe = ParcelFileDescriptor.createPipe();
        } catch (IOException e) {
            throw new FileNotFoundException(e.toString());
        }
        new Thread(name) {
            @Override
            public void run() {
                try (OutputStream out = new ParcelFileDescriptor.AutoCloseOutputStream(pipe[1])) {
                    if (name.equals("silent.png")) {
                        Thread.sleep(300_000);
                    }
                    do {
                        out.write(name.equals("nonsense.png") ? new byte[] {1, 2, 3} : name.equals("own") ? new byte[] {7, 0, 9} : png);
                    } while (name.equals("endless.png"));
                } catch (IOException | InterruptedException e) {
                    // Nobody wants more.
                }
            }
        }.start();
        return pipe[0];
    }

    @Override
    public Cursor query(Uri address, String[] columns, String selection, String[] arguments, String order) {
        return null;
    }

    @Override
    public Uri insert(Uri address, ContentValues values) {
        return null;
    }

    @Override
    public int delete(Uri address, String selection, String[] arguments) {
        return 0;
    }

    @Override
    public int update(Uri address, ContentValues values, String selection, String[] arguments) {
        return 0;
    }
}
