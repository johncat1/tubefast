Add-Type -TypeDefinition @"
using System; using System.Text; using System.Runtime.InteropServices;
public static class Look {
  [DllImport("user32.dll")] static extern IntPtr GetTopWindow(IntPtr parent);
  [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr w, uint how);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr w);
  [DllImport("user32.dll")] static extern bool IsIconic(IntPtr w);
  [DllImport("user32.dll")] static extern bool IsHungAppWindow(IntPtr w);
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern long GetWindowLongPtrW(IntPtr w, int what);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassNameW(IntPtr w, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr w, out uint p);
  [DllImport("gdi32.dll")] static extern int GetRgnBox(IntPtr r, int[] b);
  [DllImport("user32.dll")] static extern int GetWindowRgnBox(IntPtr w, int[] b);
  [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr w, int a, int[] v, int n);
  public static void All() {
    var front = GetForegroundWindow(); bool any = false;
    for (var w = GetTopWindow(IntPtr.Zero); w != IntPtr.Zero; w = GetWindow(w, 2)) {
      if (!IsWindowVisible(w)) { if (w == front) Console.WriteLine("WIN front is hidden"); continue; }
      var s = new StringBuilder(200); GetClassNameW(w, s, 200); uint p; GetWindowThreadProcessId(w, out p);
      var b = new int[4]; int got = DwmGetWindowAttribute(w, 9, b, 16); var c = new int[1]; DwmGetWindowAttribute(w, 14, c, 4); var r = new int[4];
      string name = "?"; try { name = System.Diagnostics.Process.GetProcessById((int)p).ProcessName; } catch {}
      Console.WriteLine("WIN " + (w == front ? "FRONT " : "") + name + " " + s + " frame " + got + " " + string.Join(",", b) + " look " + GetWindowLongPtrW(w, -20).ToString("x") + " cloak " + c[0] + " region " + GetWindowRgnBox(w, r) + " iconic " + IsIconic(w) + " hung " + IsHungAppWindow(w));
      any = true;
    }
    Console.WriteLine("WIN end " + any);
  }
}
"@
[Look]::All()
