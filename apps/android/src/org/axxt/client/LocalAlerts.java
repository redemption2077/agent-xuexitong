package org.axxt.client;

import android.Manifest;
import android.app.Activity;
import android.app.AlarmManager;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.net.Uri;
import android.os.Build;
import android.webkit.JsPromptResult;
import android.webkit.WebView;
import java.util.HashSet;
import java.util.Set;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/** Opt-in, non-repeating local alarms for the bundled operator WebView. */
public final class LocalAlerts {
    static final String PROMPT = "axxt:local:alerts";
    static final int PERMISSION = 504;
    private static final String CHANNEL = "axxt_reminders_v1";
    private static final String PREFIX = "org.axxt.client.LOCAL_ALERT.";
    private static final String SCOPE = "scope_id", MASK = "mask", KEYS = "keys", COUNT = "count";
    private final Activity activity;
    private final WebView client;
    private final Uri origin;
    private JsPromptResult pending;
    private JSONObject pendingData;

    LocalAlerts(Activity activity, WebView client, Uri origin) {
        this.activity = activity;
        this.client = client;
        this.origin = origin;
    }

    private static SharedPreferences prefs(Context context) {
        return context.getSharedPreferences(CHANNEL, Context.MODE_PRIVATE);
    }

    private boolean trusted(String address) {
        if (address == null) return false;
        Uri u = Uri.parse(address);
        return "http".equals(u.getScheme()) && "127.0.0.1".equals(u.getHost())
            && origin.getPort() == u.getPort() && u.getUserInfo() == null && "/".equals(u.getPath());
    }

    private static Set<String> keys(Context c) {
        return new HashSet<>(prefs(c).getStringSet(KEYS, new HashSet<>()));
    }

    private static boolean allowed(Context c) {
        if (Build.VERSION.SDK_INT >= 33 &&
            c.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) return false;
        NotificationManager manager = c.getSystemService(NotificationManager.class);
        NotificationChannel channel = manager.getNotificationChannel(CHANNEL);
        return manager.areNotificationsEnabled() && (channel == null || channel.getImportance() > NotificationManager.IMPORTANCE_NONE);
    }

    private static PendingIntent alarm(Context c, String key, boolean create) {
        Intent i = new Intent(c, Delivery.class).setAction(PREFIX + key);
        return PendingIntent.getBroadcast(c, 0, i, PendingIntent.FLAG_IMMUTABLE |
            (create ? PendingIntent.FLAG_UPDATE_CURRENT : PendingIntent.FLAG_NO_CREATE));
    }

    private static void cancel(Context c, String key) {
        PendingIntent i = alarm(c, key, false);
        if (i != null) {
            c.getSystemService(AlarmManager.class).cancel(i);
            i.cancel();
        }
        c.getSystemService(NotificationManager.class).cancel(key, 0);
    }

    private void clear() {
        Set<String> previous = keys(activity);
        prefs(activity).edit().clear().apply();
        for (String key : previous) cancel(activity, key);
    }

    private static Set<String> parse(JSONArray rows, String scope, int mask, long now, boolean future) throws JSONException {
        if (rows.length() > 32) throw new JSONException("too many slots");
        Set<String> parsed = new HashSet<>();
        for (int i = 0; i < rows.length(); i++) {
            JSONObject row = rows.getJSONObject(i);
            long at = row.getLong("at");
            String kind = row.getString("kind");
            if (!(("planner".equals(kind) && (mask & 1) != 0) || ("notice".equals(kind) && (mask & 2) != 0))
                || at < now - 86520 || at > now + 604920) throw new JSONException("invalid slot");
            if (future == (at > now)) parsed.add(scope.substring(0, 16) + "." + kind + "." + at);
        }
        return parsed;
    }

    private void replace(JSONObject data, String scope, int mask) throws JSONException {
        long now = System.currentTimeMillis() / 1000;
        Set<String> desired = parse(data.getJSONArray("items"), scope, mask, now, true);
        Set<String> previous = keys(activity);
        // Retain a delayed alarm only if its original reminder is still active.
        Set<String> retained = parse(data.getJSONArray("recent"), scope, mask, now, false);
        retained.retainAll(previous);
        retained.addAll(desired);
        prefs(activity).edit().putStringSet(KEYS, retained).putInt(COUNT, desired.size()).apply();
        for (String old : previous) if (!retained.contains(old)) cancel(activity, old);
        AlarmManager alarms = activity.getSystemService(AlarmManager.class);
        for (String key : desired) {
            if (previous.contains(key) && alarm(activity, key, false) != null) continue;
            long when = Long.parseLong(key.substring(key.lastIndexOf('.') + 1)) * 1000;
            alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, when, alarm(activity, key, true));
        }
    }

    private JSONObject status() throws JSONException {
        SharedPreferences p = prefs(activity);
        return new JSONObject().put(MASK, p.getInt(MASK, 0)).put(SCOPE, p.getString(SCOPE, ""))
            .put(COUNT, p.getInt(COUNT, 0));
    }

    boolean handle(WebView web, String source, String raw, JsPromptResult reply) {
        if (web != client || !trusted(source) || !trusted(client.getUrl()) || activity.isDestroyed() ||
            raw == null || raw.length() > 8192 || pending != null) return false;
        try {
            JSONObject request = new JSONObject(raw);
            String op = request.getString("op");
            if ("clear".equals(op)) clear();
            else if (!"status".equals(op)) {
                String scope = request.getString(SCOPE);
                int mask = request.getInt(MASK);
                if (!scope.matches("[a-f0-9]{64}") || mask < 1 || mask > 3) return false;
                if ("enable".equals(op)) {
                    if (Build.VERSION.SDK_INT >= 33 &&
                        activity.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
                        pending = reply;
                        pendingData = request;
                        activity.requestPermissions(new String[]{Manifest.permission.POST_NOTIFICATIONS}, PERMISSION);
                        return true;
                    }
                    return enable(request, reply);
                }
                if (!"replace".equals(op) || !scope.equals(prefs(activity).getString(SCOPE, "")) ||
                    prefs(activity).getInt(MASK, 0) != mask) return false;
                if (!allowed(activity)) {
                    clear();
                    reply.confirm("{\"error\":\"系统通知未获准，请检查设备设置。\"}");
                    return true;
                }
                replace(request, scope, mask);
            }
            reply.confirm(status().toString());
            return true;
        } catch (JSONException | RuntimeException e) {
            pending = null;
            pendingData = null;
            return false;
        }
    }

    private boolean enable(JSONObject request, JsPromptResult reply) throws JSONException {
        if (!allowed(activity)) {
            reply.confirm("{\"error\":\"系统通知未获准，请检查设备设置。\"}");
            return true;
        }
        String scope = request.getString(SCOPE);
        if (!scope.equals(prefs(activity).getString(SCOPE, ""))) clear();
        NotificationChannel channel = new NotificationChannel(CHANNEL, "本机日程与通知提醒", NotificationManager.IMPORTANCE_DEFAULT);
        channel.setShowBadge(false);
        channel.setLockscreenVisibility(Notification.VISIBILITY_PRIVATE);
        activity.getSystemService(NotificationManager.class).createNotificationChannel(channel);
        prefs(activity).edit().putString(SCOPE, scope).putInt(MASK, request.getInt(MASK)).apply();
        reply.confirm(status().toString());
        return true;
    }

    void permissionResult() {
        JsPromptResult reply = pending;
        JSONObject request = pendingData;
        pending = null;
        pendingData = null;
        if (reply == null) return;
        try {
            if (!activity.isDestroyed() && trusted(client.getUrl()) && request != null && enable(request, reply)) return;
        } catch (JSONException | RuntimeException ignored) {}
        reply.cancel();
    }
    void destroy() {
        if (pending != null) pending.cancel();
        pending = null;
        pendingData = null;
    }

    /** Non-exported. A queued broadcast after logout cannot pass the active-slot check. */
    public static final class Delivery extends BroadcastReceiver {
        @Override public void onReceive(Context c, Intent intent) {
            String action = intent.getAction();
            if (action == null || !action.startsWith(PREFIX)) return;
            String key = action.substring(PREFIX.length());
            String scope = prefs(c).getString(SCOPE, "");
            int mask = prefs(c).getInt(MASK, 0);
            if (scope.length() != 64 || !key.startsWith(scope.substring(0,16) + ".") ||
                !keys(c).contains(key) || !allowed(c)) return;
            boolean planner = key.contains(".planner.");
            if ((mask & (planner ? 1 : 2)) == 0) return;
            Intent open = new Intent(c, MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP | Intent.FLAG_ACTIVITY_SINGLE_TOP);
            PendingIntent tap = PendingIntent.getActivity(c, 0, open, PendingIntent.FLAG_IMMUTABLE);
            Notification message = new Notification.Builder(c, CHANNEL)
                .setSmallIcon(android.R.drawable.ic_popup_reminder)
                .setContentTitle("Agent 学习通")
                .setContentText(planner ? "有日程到达提醒时间，请打开应用查看。" : "有通知到达提醒时间，请打开应用查看。")
                .setContentIntent(tap).setAutoCancel(true).setVisibility(Notification.VISIBILITY_PRIVATE).build();
            try { c.getSystemService(NotificationManager.class).notify(key, 0, message); }
            catch (SecurityException ignored) {} // Permission may have been revoked since the check.
        }
    }
}
