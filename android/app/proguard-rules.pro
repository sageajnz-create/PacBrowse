-keepattributes *Annotation*,JavascriptInterface
-keep public class com.pacbrowse.app.MainActivity$PacBrowseBridge {
    @android.webkit.JavascriptInterface <methods>;
    <init>(...);
}
-keepclassmembers class com.pacbrowse.app.MainActivity$PacBrowseBridge {
    @android.webkit.JavascriptInterface <methods>;
}
-keepclassmembers class * {
    @android.webkit.JavascriptInterface <methods>;
}
-keep public class * extends android.webkit.WebViewClient {
    public *;
}
-keep public class * extends android.webkit.WebChromeClient {
    public *;
}
-keep class androidx.webkit.** { *; }
-dontwarn androidx.webkit.**
