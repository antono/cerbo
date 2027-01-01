package info.antono.cerbo.app

import android.os.Bundle
import android.view.View
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    keepClearOfSystemBars(findViewById(android.R.id.content))
  }

  // The page calls `CerboAndroid.setSystemBars` when the app theme changes
  // (src/lib/android-bars.ts).
  override fun onWebViewCreate(webView: WebView) {
    webView.addJavascriptInterface(SystemBars(), "CerboAndroid")
  }

  // Apps targeting SDK 35+ draw under the status and navigation bars, and the
  // WebView does not hand those insets to CSS reliably. Pad the content view
  // instead: the page starts below the status bar (Cerbo's top bar was under
  // it) and ends above the navigation bar and the keyboard, so the line being
  // typed stays visible.
  private fun keepClearOfSystemBars(content: View) {
    ViewCompat.setOnApplyWindowInsetsListener(content) { view, insets ->
      val bars = insets.getInsets(
        WindowInsetsCompat.Type.systemBars() or
          WindowInsetsCompat.Type.displayCutout() or
          WindowInsetsCompat.Type.ime()
      )
      view.setPadding(bars.left, bars.top, bars.right, bars.bottom)
      WindowInsetsCompat.CONSUMED
    }
  }

  // The bars follow the app theme, not the system one: the padding behind
  // them takes the top bar's color, and their icons are dark on a light theme.
  private inner class SystemBars {
    @JavascriptInterface
    fun setSystemBars(dark: Boolean, color: Int) {
      runOnUiThread {
        findViewById<View>(android.R.id.content).setBackgroundColor(color)
        WindowCompat.getInsetsController(window, window.decorView).apply {
          isAppearanceLightStatusBars = !dark
          isAppearanceLightNavigationBars = !dark
        }
      }
    }
  }
}
