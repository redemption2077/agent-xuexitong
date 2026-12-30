package org.axxt.client;

import android.app.Activity;
import android.Manifest;
import android.content.pm.PackageManager;
import android.content.*;
import android.net.Uri;
import android.os.Bundle;
import android.provider.MediaStore;
import android.view.WindowInsets;
import android.webkit.*;
import android.widget.TextView;
import android.widget.FrameLayout;
import android.view.WindowInsetsController;

public final class MainActivity extends Activity {
    static { System.loadLibrary("axxt_mobile"); }
    private static native String start(String privateRoot, boolean demo);
    private WebView view;
    private ExamView examView;
    private SignInPane signIn;
    private OfflineFiles offline;
    private LocalAlerts alerts;
    private volatile Uri origin;
    private ValueCallback<Uri[]> picker;
    private static final int PICK = 501, POSITION = 502;
    private GeolocationPermissions.Callback positionPrompt;
    private String positionOrigin;

    @Override protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        view = new WebView(this);
        FrameLayout root = new FrameLayout(this);
        root.setBackgroundColor(0xfff4f6fa);
        root.addView(view, new FrameLayout.LayoutParams(-1, -1));
        setContentView(root);
        if (android.os.Build.VERSION.SDK_INT >= 30) {
            WindowInsetsController controller = getWindow().getInsetsController();
            int flags = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
            if (controller != null) controller.setSystemBarsAppearance(flags, flags);
        }
        root.setOnApplyWindowInsetsListener((v, insets) -> {
            if (android.os.Build.VERSION.SDK_INT >= 30) {
                android.graphics.Insets safe = insets.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
                v.setPadding(safe.left,safe.top,safe.right,Math.max(safe.bottom, insets.getInsets(WindowInsets.Type.ime()).bottom));
                return WindowInsets.CONSUMED;
            }
            return insets;
        });
        WebSettings settings = view.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(true);
        settings.setGeolocationEnabled(true);
        settings.setUserAgentString(settings.getUserAgentString()+" AgentXuexitong/0.2");
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(false);
        settings.setCacheMode(WebSettings.LOAD_NO_CACHE);
        settings.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);
        view.setWebViewClient(new WebViewClient() {
            @Override public boolean shouldOverrideUrlLoading(WebView web, WebResourceRequest request) {
                Uri dest = request.getUrl();
                if (request.isForMainFrame() && request.hasGesture() && !request.isRedirect() &&
                    "GET".equals(request.getMethod()) && web.getUrl() != null && allowed(Uri.parse(web.getUrl())) &&
                    dest.toString().matches("https://(?:book[.]chaoxing[.]com/ebook/read_[0-9a-f]{41}[.]html|ssvideo[.]superlib[.]com/pc/video/play[?]sid=[0-9]{10}&d=[0-9a-f]{32})")) {
                    try { startActivity(new Intent(Intent.ACTION_VIEW, dest).addCategory(Intent.CATEGORY_BROWSABLE)); }
                    catch (ActivityNotFoundException | SecurityException ignored) {
                        android.widget.Toast.makeText(MainActivity.this, "未找到可用的浏览器，请复制地址。", android.widget.Toast.LENGTH_SHORT).show();
                    }
                    return true;
                }
                return !allowed(dest);
            }
            @Override public WebResourceResponse shouldInterceptRequest(WebView web, WebResourceRequest request) {
                Uri u = request.getUrl();
                if (!request.isForMainFrame() && "https".equals(u.getScheme()) &&
                    "tile.openstreetmap.org".equals(u.getHost()) && u.getPort()==-1 && u.getUserInfo()==null &&
                    u.getPath()!=null && u.getPath().matches("/[0-9]{1,2}/[0-9]{1,6}/[0-9]{1,6}[.]png")) return null;
                if (!allowed(u) && !"data".equals(u.getScheme()) && !"blob".equals(u.getScheme()))
                    return new WebResourceResponse("text/plain","utf-8",null);
                return null;
            }
        });
        view.setWebChromeClient(new WebChromeClient() {
            @Override public boolean onJsPrompt(WebView web, String source, String message, String value, JsPromptResult result) {
                if (LocalAlerts.PROMPT.equals(message)) {
                    if (alerts == null || !alerts.handle(web, source, value, result)) result.cancel();
                    return true;
                }
                if (!OfflineFiles.PROMPT.equals(message)) return false;
                if (offline != null && offline.begin(web, source, value)) result.confirm("started");
                else result.cancel();
                return true;
            }
            @Override public void onGeolocationPermissionsShowPrompt(String source, GeolocationPermissions.Callback cb){
                if(source==null || !allowed(Uri.parse(source)) || view.getUrl()==null ||
                   !allowed(Uri.parse(view.getUrl())) || positionPrompt!=null){
                    cb.invoke(source,false,false);return;
                }
                if(hasPositionPermission()){cb.invoke(source,true,false);return;}
                positionPrompt=cb;positionOrigin=source;
                requestPermissions(new String[]{Manifest.permission.ACCESS_COARSE_LOCATION,Manifest.permission.ACCESS_FINE_LOCATION},POSITION);
            }
            @Override public void onGeolocationPermissionsHidePrompt(){
                positionPrompt=null;positionOrigin=null;
            }
            @Override public boolean onShowFileChooser(WebView web, ValueCallback<Uri[]> callback, FileChooserParams options) {
                if (picker!=null) picker.onReceiveValue(null);
                picker=callback;
                Intent pick = new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE);
                boolean image = false;
                for (String t : options.getAcceptTypes()) if (t.startsWith("image/")) image=true;
                pick.setType(image ? "image/*" : "*/*");
                Intent chooser = Intent.createChooser(pick, "选择文件");
                CaptureProvider.file(MainActivity.this).delete();
                if (image) {
                    Intent photo = new Intent(MediaStore.ACTION_IMAGE_CAPTURE);
                    photo.putExtra(MediaStore.EXTRA_OUTPUT, CaptureProvider.PHOTO);
                    photo.setClipData(ClipData.newRawUri("photo",CaptureProvider.PHOTO));
                    photo.addFlags(Intent.FLAG_GRANT_WRITE_URI_PERMISSION | Intent.FLAG_GRANT_READ_URI_PERMISSION);
                    if (photo.resolveActivity(getPackageManager())!=null)
                        chooser.putExtra(Intent.EXTRA_INITIAL_INTENTS,new Intent[]{photo});
                }
                try { startActivityForResult(chooser,PICK); }
                catch (ActivityNotFoundException e) { picker=null;callback.onReceiveValue(null); }
                return true;
            }
        });
        final boolean demo = getIntent().getBooleanExtra("demo",false);
        new Thread(() -> {
            String url=start(getNoBackupFilesDir().getAbsolutePath(),demo);
            runOnUiThread(() -> {
                if (isDestroyed()) return;
                if (url==null||!url.startsWith("http://127.0.0.1:")) {
                    TextView message=new TextView(this);
                    message.setText("本机服务启动失败。请检查可用空间并重新打开应用。");
                    setContentView(message);return;
                }
                origin=Uri.parse(url);
                offline=new OfflineFiles(this,view,origin);
                if (!demo) alerts=new LocalAlerts(this,view,origin);
                examView=new ExamView(this,root,view);
                if (!demo) signIn=new SignInPane(this,root,view);
                view.loadUrl(url);
            });
        },"axxt-start").start();
    }
    private boolean allowed(Uri u) {
        return origin!=null && "http".equals(u.getScheme()) && "127.0.0.1".equals(u.getHost()) &&
            origin.getPort()==u.getPort() && u.getUserInfo()==null;
    }
    private boolean hasPositionPermission(){
        return checkSelfPermission(Manifest.permission.ACCESS_FINE_LOCATION)==PackageManager.PERMISSION_GRANTED ||
            checkSelfPermission(Manifest.permission.ACCESS_COARSE_LOCATION)==PackageManager.PERMISSION_GRANTED;
    }
    @Override public void onRequestPermissionsResult(int code,String[] permissions,int[] results){
        super.onRequestPermissionsResult(code,permissions,results);
        if (code == LocalAlerts.PERMISSION) {
            if (alerts != null) alerts.permissionResult();
            return;
        }
        if(code!=POSITION||positionPrompt==null)return;
        GeolocationPermissions.Callback answer=positionPrompt;
        String source=positionOrigin;
        positionPrompt=null;positionOrigin=null;
        answer.invoke(source,results.length>0&&hasPositionPermission()&&view.getUrl()!=null&&
                      allowed(Uri.parse(view.getUrl()))&&allowed(Uri.parse(source)),false);
    }
    @Override protected void onActivityResult(int code,int result,Intent data) {
        super.onActivityResult(code,result,data);
        if (code == OfflineFiles.CREATE) {
            if (offline != null) offline.result(result, data);
            return;
        }
        if (code!=PICK || picker==null) return;
        revokeUriPermission(CaptureProvider.PHOTO,Intent.FLAG_GRANT_WRITE_URI_PERMISSION | Intent.FLAG_GRANT_READ_URI_PERMISSION);
        Uri uri=null;
        if (result==RESULT_OK) {
            if (CaptureProvider.file(this).length()>0) uri=CaptureProvider.PHOTO;
            else if (data!=null && data.getData()!=null && "content".equals(data.getData().getScheme())) uri=data.getData();
        }
        picker.onReceiveValue(uri==null?null:new Uri[]{uri});picker=null;
    }
    @Override protected void onDestroy(){
        if(alerts!=null)alerts.destroy();
        if(positionPrompt!=null)positionPrompt.invoke(positionOrigin,false,false);
        positionPrompt=null;positionOrigin=null;
        if(signIn!=null)signIn.destroy();
        if(examView!=null)examView.destroy();
        if(picker!=null)picker.onReceiveValue(null);
        if(view!=null)view.destroy();
        CaptureProvider.file(this).delete();
        super.onDestroy();
    }
}
