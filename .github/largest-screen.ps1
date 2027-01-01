Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class Screen {
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
  public struct Mode {
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Device;
    public short Spec, Driver, Size, Extra;
    public int Fields, X, Y, Turn, Fixed;
    public short Color, Duplex, YResolution, TrueType, Collate;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Form;
    public short Pixels;
    public int Bits, Width, Height, Flags, Rate, A, B, C, D, E, F, G, H;
  }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool EnumDisplaySettingsW(string device, int at, ref Mode mode);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int ChangeDisplaySettingsW(ref Mode mode, int flags);
  public static string Largest() {
    var best = new Mode(); var mode = new Mode(); mode.Size = (short)Marshal.SizeOf(typeof(Mode));
    for (int at = 0; EnumDisplaySettingsW(null, at, ref mode); at++) if ((long)mode.Width * mode.Height > (long)best.Width * best.Height) best = mode;
    return best.Width + "x" + best.Height + " answered " + ChangeDisplaySettingsW(ref best, 0);
  }
}
"@
"SCREEN " + [Screen]::Largest()
