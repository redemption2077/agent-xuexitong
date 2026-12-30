package org.axxt.client;

import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.net.Uri;
import android.provider.DocumentsContract;
import android.util.Base64;
import android.webkit.MimeTypeMap;
import android.webkit.WebView;
import android.widget.Toast;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.Proxy;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.util.Locale;
import org.json.JSONException;
import org.json.JSONObject;

/** The system picker grants access to one destination. No filesystem or JavascriptInterface permission. */
final class OfflineFiles {
    static final int CREATE = 503;
    static final String PROMPT = "axxt:offline:export";
    private final Activity activity;
    private final WebView client;
    private final Uri origin;
    private Export pending;
    private boolean saving;

    OfflineFiles(Activity activity, WebView client, Uri origin) {
        this.activity = activity;
        this.client = client;
        this.origin = origin;
    }

    private boolean local(String address) {
        if (address == null) return false;
        Uri u = Uri.parse(address);
        return "http".equals(u.getScheme()) && "127.0.0.1".equals(u.getHost())
            && origin.getPort() == u.getPort() && u.getUserInfo() == null && "/".equals(u.getPath());
    }

    private static final class Export {
        final String account, id, name, hash, peer;
        final long bytes;
        Export(String request) throws JSONException {
            JSONObject json = new JSONObject(request);
            account = json.getString("account_id");
            peer = json.optString("device_id", "");
            id = json.getString("offline_id");
            name = json.getString("name");
            hash = json.getString("sha256");
            bytes = json.getLong("bytes");
            if (!id.matches("[a-zA-Z0-9_-]{32}") || !account.matches("primary|demo2|a_[0-9a-f]{24}") ||
                (!peer.isEmpty() && !peer.matches("[a-zA-Z0-9_-]{32}")) ||
                !hash.matches("[a-f0-9]{64}") || bytes < 1 || bytes > 524288000L ||
                name.isEmpty() || name.startsWith(".") || name.getBytes(StandardCharsets.UTF_8).length > 210 ||
                name.matches("(?s).*[\\\\/:\\p{Cntrl}].*")) throw new JSONException("invalid metadata");
        }
    }

    boolean begin(WebView requester, String address, String request) {
        if (client != requester || !local(address) || !local(client.getUrl()) || request == null ||
            request.length() > 2048 || pending != null || saving || activity.isDestroyed()) return false;
        try {
            Export item = new Export(request);
            String extension = item.name.substring(item.name.lastIndexOf('.')+1).toLowerCase(Locale.ROOT);
            String type = MimeTypeMap.getSingleton().getMimeTypeFromExtension(extension);
            Intent intent = new Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
                .setType(type == null ? "application/octet-stream" : type)
                .putExtra(Intent.EXTRA_TITLE, item.name);
            pending = item;
            activity.startActivityForResult(intent, CREATE);
            return true;
        } catch (JSONException | ActivityNotFoundException | SecurityException e) {
            pending = null;
            return false;
        }
    }

    void result(int code, Intent data) {
        Export item = pending;
        pending = null;
        if (code != Activity.RESULT_OK || data == null || item == null || !local(client.getUrl())) return;
        Uri target = data.getData();
        if (target == null || !"content".equals(target.getScheme()) ||
            !DocumentsContract.isDocumentUri(activity, target) ||
            (data.getFlags() & Intent.FLAG_GRANT_WRITE_URI_PERMISSION) == 0) {
            notice("没有取得文件写入权限，请重新选择位置。");
            return;
        }
        saving = true;
        new Thread(() -> {
            boolean saved;
            try { saved = copy(item, target); } catch (Exception e) { saved = false; }
            String message = saved ? "已导出到选定位置" : "未能完成导出，请检查空间和目标位置是否有未完成的文件。";
            activity.runOnUiThread(() -> { saving = false; notice(message); });
        }, "axxt-offline-export").start();
    }

    private boolean copy(Export item, Uri target) throws Exception {
        String service = item.peer.isEmpty() ? "/api/offline/" : "/api/delivery/file/";
        URL url = new URL("http", "127.0.0.1", origin.getPort(), service + item.id);
        HttpURLConnection c = (HttpURLConnection) url.openConnection(Proxy.NO_PROXY);
        c.setInstanceFollowRedirects(false);
        c.setUseCaches(false);
        c.setConnectTimeout(5000);
        c.setReadTimeout(120000);
        c.setRequestProperty("Authorization", "Bearer " + origin.getFragment());
        c.setRequestProperty("X-Axxt-Account", item.account);
        if (!item.peer.isEmpty()) c.setRequestProperty("X-Axxt-Target", item.peer);
        c.setRequestProperty("Accept-Encoding", "identity");
        String name = Base64.encodeToString(item.name.getBytes(StandardCharsets.UTF_8),
            Base64.URL_SAFE | Base64.NO_PADDING | Base64.NO_WRAP);
        try {
            if (c.getResponseCode() != 200 || !"application/octet-stream".equals(c.getContentType()) ||
                !item.hash.equals(c.getHeaderField("X-Axxt-Sha256")) || !name.equals(c.getHeaderField("X-Axxt-File")) ||
                c.getContentLengthLong() != item.bytes) return false;
            try (InputStream in = c.getInputStream();
                 OutputStream out = activity.getContentResolver().openOutputStream(target, "w")) {
                if (out == null) return false;
                long total = 0;
                byte[] block = new byte[65536];
                for (int n; (n = in.read(block)) >= 0;) {
                    total += n;
                    if (total > item.bytes) return false;
                    out.write(block, 0, n);
                }
                out.flush();
                return total == item.bytes;
            }
        } finally {
            c.disconnect();
        }
    }

    private void notice(String text) {
        if (!activity.isDestroyed()) Toast.makeText(activity, text, Toast.LENGTH_LONG).show();
    }
}
