package org.axxt.client;

import android.app.Activity;
import android.graphics.Bitmap;
import android.graphics.Color;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.webkit.CookieManager;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.Button;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.TextView;
import android.widget.Toast;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.net.URI;
import java.util.Arrays;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** User-controlled HTTPS sign-in. Never inject scripts or install a page bridge. */
final class SignInPane {
    private static native String fetch();
    private static native void closed(String ticket, String result);
    private static final String LOGIN =
        "https://passport2.chaoxing.com/login?refer=https%3A%2F%2Fi.chaoxing.com";
    private static final List<String> SITES = Arrays.asList(
        "chaoxing.com", "passport2.chaoxing.com", "i.chaoxing.com",
        "passport.chaoxing.com", "mooc1.chaoxing.com", "mooc2-ans.chaoxing.com");
    private final Activity activity;
    private final FrameLayout root;
    private final WebView workspace;
    private final Handler ui = new Handler(Looper.getMainLooper());
    private String active;
    private WebView web;
    private LinearLayout pane;
    private boolean stopped;
    private long deadline;

    SignInPane(Activity activity, FrameLayout root, WebView workspace) {
        this.activity = activity;
        this.root = root;
        this.workspace = workspace;
        ui.post(this::poll);
    }
    private void poll() {
        if (stopped) return;
        if (active != null) {
            if (SystemClock.elapsedRealtime() >= deadline) close("");
        } else if (activity.hasWindowFocus()) {
            String next = fetch();
            if (next != null) show(next);
        }
        ui.postDelayed(this::poll, 450);
    }

    static String host(String address, boolean export) {
        if (address == null) return null;
        try {
            URI u = URI.create(address);
            String host = u.getHost();
            if (!"https".equals(u.getScheme()) || host == null || !host.equals(u.getRawAuthority())) return null;
            if (SITES.contains(host)) return host;
            if (!export && (host.endsWith(".chaoxing.com") || host.endsWith(".edu.cn"))) return host;
        } catch (IllegalArgumentException ignored) { }
        return null;
    }

    private void show(String id) {
        active = id;
        deadline = SystemClock.elapsedRealtime() + 295000;
        pane = new LinearLayout(activity);
        pane.setOrientation(LinearLayout.VERTICAL);
        pane.setBackgroundColor(Color.WHITE);
        LinearLayout controls = new LinearLayout(activity);
        controls.setGravity(Gravity.CENTER_VERTICAL);
        Button cancel = new Button(activity);
        cancel.setText("取消");
        cancel.setOnClickListener(v -> close(""));
        Button save = new Button(activity);
        save.setText("完成登录");
        save.setEnabled(false);
        TextView label = new TextView(activity);
        label.setTextColor(Color.DKGRAY);
        label.setText("passport2.chaoxing.com");
        label.setGravity(Gravity.CENTER);
        label.setTextSize(12);
        controls.addView(cancel);
        controls.addView(label, new LinearLayout.LayoutParams(0, -2, 1));
        controls.addView(save);
        pane.addView(controls, new LinearLayout.LayoutParams(-1, -2));
        WebView local = new WebView(activity);
        web = local;
        WebSettings settings = local.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setJavaScriptCanOpenWindowsAutomatically(false);
        settings.setSupportMultipleWindows(false);
        settings.setDomStorageEnabled(false);
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(false);
        settings.setGeolocationEnabled(false);
        settings.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);
        settings.setCacheMode(WebSettings.LOAD_NO_CACHE);
        local.setImportantForAutofill(View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS);
        local.setWebViewClient(new WebViewClient() {
            @Override public boolean shouldOverrideUrlLoading(WebView v, WebResourceRequest req) {
                return host(req.getUrl().toString(), false) == null;
            }
            @Override public WebResourceResponse shouldInterceptRequest(WebView v, WebResourceRequest req) {
                if (host(req.getUrl().toString(), false) != null) return null;
                return new WebResourceResponse("text/plain", "UTF-8", null);
            }
            @Override public void onPageStarted(WebView v, String url, Bitmap icon) {
                save.setEnabled(false);
                String name = host(url, false);
                label.setText(name == null ? "" : name);
            }
            @Override public void onPageFinished(WebView v, String url) {
                if (web != v || !url.equals(v.getUrl())) return;
                label.setText(host(url, false));
                save.setEnabled(host(url, true) != null);
            }
        });
        pane.addView(local, new LinearLayout.LayoutParams(-1, 0, 1));
        workspace.setVisibility(View.INVISIBLE);
        root.addView(pane, new FrameLayout.LayoutParams(-1, -1));
        CookieManager jar = CookieManager.getInstance();
        jar.setAcceptThirdPartyCookies(local, false);
        jar.removeAllCookies(done -> {
            if (id.equals(active) && web == local) local.loadUrl(LOGIN);
        });
        save.setOnClickListener(v -> {
            if (!id.equals(active) || web != local || host(local.getUrl(), true) == null) return;
            try {
                String result = receipt(jar, settings.getUserAgentString());
                if (result != null && result.length() < 260000) {
                    close(result);
                    return;
                }
            } catch (JSONException ignored) { }
            Toast.makeText(activity, "请先完成网页登录。", Toast.LENGTH_SHORT).show();
        });
    }

    private static Map<String, String> forSite(CookieManager jar, String domain) {
        Map<String, String> values = new HashMap<>();
        String header = jar.getCookie("https://" + domain + "/");
        if (header != null) for (String part : header.split(";")) {
            String pair = part.trim();
            int i = pair.indexOf('=');
            if (i > 0) values.put(pair.substring(0, i), pair.substring(i + 1));
        }
        return values;
    }

    private static String receipt(CookieManager jar, String userAgent) throws JSONException {
        // WebView exposes a Cookie header, not original attributes. Reconstruct only
        // root-path entries. A parent-domain value must be visible on both the
        // parent host and the login and account subdomains; otherwise pin to host.
        Map<String, String> common = forSite(jar, "chaoxing.com");
        Map<String, String> login = forSite(jar, "passport2.chaoxing.com");
        Map<String, String> account = forSite(jar, "i.chaoxing.com");
        common.entrySet().removeIf(e -> !e.getValue().equals(login.get(e.getKey()))
            || !e.getValue().equals(account.get(e.getKey())));
        JSONArray rows = new JSONArray();
        boolean hasUser = false;
        for (String domain : SITES) {
            boolean base = domain.equals("chaoxing.com");
            Map<String, String> site = base ? common : forSite(jar, domain);
            for (Map.Entry<String, String> pair : site.entrySet()) {
                if (!base && pair.getValue().equals(common.get(pair.getKey()))) continue;
                if ("_uid".equals(pair.getKey())) hasUser = true;
                rows.put(new JSONObject().put("name", pair.getKey()).put("value", pair.getValue())
                    .put("domain", domain).put("hostOnly", !base).put("httpOnly", true).put("path", "/"));
            }
        }
        if (!hasUser) return null;
        return new JSONObject().put("agent", userAgent).put("cookies", rows).toString();
    }

    private void close(String result) {
        String ticket = active;
        if (ticket == null) return;
        active = null;
        web.stopLoading();
        web.setWebViewClient(new WebViewClient());
        web.clearHistory();
        pane.removeView(web);
        web.destroy();
        web = null;
        root.removeView(pane);
        pane = null;
        workspace.setVisibility(View.VISIBLE);
        // Do not release the Rust reservation until the app cookie store is clear.
        CookieManager.getInstance().removeAllCookies(done -> closed(ticket, result));
    }
    void destroy() {
        stopped = true;
        ui.removeCallbacksAndMessages(null);
        close("");
    }
}
