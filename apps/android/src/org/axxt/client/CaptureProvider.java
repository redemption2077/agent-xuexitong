package org.axxt.client;

import android.content.*;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;
import java.io.File;
import java.io.FileNotFoundException;

/** A grant applies only to the one temporary image created by the camera picker. */
public final class CaptureProvider extends ContentProvider {
    static final Uri PHOTO = Uri.parse("content://org.axxt.client.capture/photo.jpg");
    static File file(Context c) { return new File(c.getCacheDir(), "photo.jpg"); }
    @Override public boolean onCreate() { return true; }
    @Override public String getType(Uri uri) { return PHOTO.equals(uri) ? "image/jpeg" : null; }
    @Override public ParcelFileDescriptor openFile(Uri uri, String mode) throws FileNotFoundException {
        if (!PHOTO.equals(uri)) throw new FileNotFoundException();
        int flags = mode.contains("w") ? ParcelFileDescriptor.MODE_CREATE | ParcelFileDescriptor.MODE_TRUNCATE |
            ParcelFileDescriptor.MODE_READ_WRITE : ParcelFileDescriptor.MODE_READ_ONLY;
        return ParcelFileDescriptor.open(file(getContext()), flags);
    }
    @Override public Cursor query(Uri uri, String[] projection, String filter, String[] params, String sort) {
        if (!PHOTO.equals(uri)) return null;
        if (projection == null) projection = new String[] {OpenableColumns.DISPLAY_NAME,OpenableColumns.SIZE};
        MatrixCursor result = new MatrixCursor(projection);
        MatrixCursor.RowBuilder row = result.newRow();
        for (String key:projection) {
            if (OpenableColumns.DISPLAY_NAME.equals(key)) row.add("photo.jpg");
            else if (OpenableColumns.SIZE.equals(key)) row.add(file(getContext()).length());
            else row.add(null);
        }
        return result;
    }
    @Override public int delete(Uri u,String where,String[] args) { return 0; }
    @Override public int update(Uri u,ContentValues v,String f,String[] a) { return 0; }
    @Override public Uri insert(Uri u,ContentValues v) { return null; }
}
