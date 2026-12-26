// VRGallerySetup.exe: the whole installer in one file, the way OrbitOverlaySetup.exe is.
//
// Compiled by make.ps1 with the C# compiler that ships inside Windows (.NET
// Framework, so C# 5: no newer syntax here) -- nothing to download to build it, and nothing
// to install to run it. The same source is built twice: with the app zipped inside it is the
// installer; without a payload it is "Uninstall VR Gallery.exe", which travels in the app folder.
//
// Per user, no administrator: %LOCALAPPDATA%\Programs\VRGallery, a Start menu entry, an
// optional desktop one, and a line in Settings > Apps.
//
// It owns ONLY what it put there (the top-level names in the payload, and _internal, where the
// Python versions before 3.0 kept their parts). An update moves those
// aside, moves the new ones in, and puts the old ones back if anything fails; the uninstaller
// removes those and the folder only once it is empty. The photo library lives next door in
// %LOCALAPPDATA%\VRGallery, and a folder holding one is refused as a place to install to.
//
//   --quiet            no window; exit code 0 or 1
//   --dir <folder>     install to / uninstall from this folder
//   --no-shortcuts     leave the desktop and the Start menu alone
//   --no-register      leave Settings > Apps alone
//   --launch           start the app afterwards (quiet mode)
//   --library <folder> the library of the app that is running there, for testing
//   --shot <png>       draw the window's page into a file and exit (--page 0..3)
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Text;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Threading;
using System.Windows.Forms;
using Microsoft.Win32;

static class Setup
{
    public const string AppName = "VR Gallery", Slug = "VRGallery", Exe = "VRGallery.exe", OldParts = "_internal";
    public const string Uninstaller = "Uninstall VR Gallery.exe", OldUninstaller = "Uninstall VR Gallery.cmd";
    const string UninstallKey = @"Software\Microsoft\Windows\CurrentVersion\Uninstall\VRGallery";
    const string RunKey = @"Software\Microsoft\Windows\CurrentVersion\Run";

    public static readonly bool HasPayload =
        Assembly.GetExecutingAssembly().GetManifestResourceNames().Contains("payload.zip");

    public static string Version
    {
        get
        {
            Version v = Assembly.GetExecutingAssembly().GetName().Version;
            return v.Major + "." + v.Minor + "." + v.Build;
        }
    }

    public static Stream Resource(string name)
    {
        return Assembly.GetExecutingAssembly().GetManifestResourceStream(name);
    }

    static string Local { get { return Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData); } }
    public static string DataDir { get { return Path.Combine(Local, Slug); } }
    /// The web view's own files (tauri.conf.json: identifier).
    static string BrowserDir { get { return Path.Combine(Local, "vrgallery.desktop"); } }
    static string _library = DataDir;
    static string DesktopLink { get { return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory), AppName + ".lnk"); } }
    static string StartLink { get { return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Programs), AppName + ".lnk"); } }

    /// Where it is installed already, or where it goes.
    public static string DefaultDir()
    {
        using (RegistryKey k = Registry.CurrentUser.OpenSubKey(UninstallKey))
        {
            string reg = k == null ? null : k.GetValue("InstallLocation") as string;
            if (!string.IsNullOrEmpty(reg) && File.Exists(Path.Combine(reg, Exe))) return reg;
        }
        return Path.Combine(Local, "Programs", Slug);
    }

    public static bool Installed(string dir) { return File.Exists(Path.Combine(dir, Exe)); }
    public static bool HasDesktopLink { get { return File.Exists(DesktopLink); } }

    static string Norm(string p)
    {
        return Path.GetFullPath(p).TrimEnd(Path.DirectorySeparatorChar, Path.AltDirectorySeparatorChar);
    }

    static bool Same(string a, string b) { return string.Equals(Norm(a), Norm(b), StringComparison.OrdinalIgnoreCase); }

    /// Why this folder cannot be used, or null. The one that matters: the photo library's own.
    public static string Refuse(string dir)
    {
        string full;
        try { full = Norm(dir); }
        catch (Exception) { return "That is not a folder name Windows can use."; }
        if (Same(full, DataDir) || File.Exists(Path.Combine(full, "vrgallery.db")) || File.Exists(Path.Combine(full, "vrchronicle.db")))
            return "That folder holds your VR Gallery library. Pick another one.";
        if (Path.GetPathRoot(full) == full + "\\" || full.Length <= 3) return "Pick a folder, not a whole drive.";
        if (File.Exists(full)) return "There is a file with that name.";
        return null;
    }

    // ------------------------------------------------------------------ install

    public static void Install(string dir, bool shortcuts, bool desktop, bool register, Action<double> progress)
    {
        string why = Refuse(dir);
        if (why != null) throw new InvalidOperationException(why);
        dir = Norm(dir);
        bool existed = Directory.Exists(dir);
        Directory.CreateDirectory(dir);
        string tag = Process.GetCurrentProcess().Id.ToString();
        string fresh = Path.Combine(dir, ".new-" + tag), old = Path.Combine(dir, ".old-" + tag);
        try
        {
            Unpack(fresh, progress);
            CloseRunning(dir);
            Swap(dir, fresh, old);
        }
        catch
        {
            Wipe(fresh);
            if (!existed) try { Directory.Delete(dir); } catch (Exception) { }
            throw;
        }
        Wipe(fresh);
        Wipe(old);

        string exe = Path.Combine(dir, Exe);
        if (shortcuts)
        {
            Link(StartLink, exe, dir);
            if (desktop) Link(DesktopLink, exe, dir);
        }
        if (register) Register(dir, exe);
        progress(1);
    }

    static void Unpack(string to, Action<double> progress)
    {
        Directory.CreateDirectory(to);
        string root = Norm(to) + Path.DirectorySeparatorChar;
        using (Stream s = Resource("payload.zip"))
        using (ZipArchive zip = new ZipArchive(s, ZipArchiveMode.Read))
        {
            double total = Math.Max(1, zip.Entries.Sum(e => (double)e.Length)), done = 0;
            byte[] buf = new byte[1 << 18];
            foreach (ZipArchiveEntry e in zip.Entries)
            {
                string rel = e.FullName.Replace('/', Path.DirectorySeparatorChar);
                string path = Path.GetFullPath(Path.Combine(to, rel));
                if (!path.StartsWith(root, StringComparison.OrdinalIgnoreCase)) throw new InvalidDataException("bad entry: " + rel);
                if (rel.EndsWith("\\")) { Directory.CreateDirectory(path); continue; }
                Directory.CreateDirectory(Path.GetDirectoryName(path));
                using (Stream src = e.Open())
                using (FileStream dst = new FileStream(path, FileMode.CreateNew))
                {
                    int n;
                    while ((n = src.Read(buf, 0, buf.Length)) > 0)
                    {
                        dst.Write(buf, 0, n);
                        done += n;
                        progress(0.96 * done / total);
                    }
                }
                File.SetLastWriteTime(path, e.LastWriteTime.DateTime);
            }
        }
        if (!File.Exists(Path.Combine(to, Exe))) throw new InvalidDataException("the installer is damaged: download it again");
    }

    /// The new files in, the old ones aside -- and back again if any of it fails.
    static void Swap(string dir, string fresh, string old)
    {
        Directory.CreateDirectory(old);
        List<string> aside = new List<string>(), placed = new List<string>();
        try
        {
            List<string> names = Directory.GetFileSystemEntries(fresh).Select(Path.GetFileName).Concat(new[] { OldUninstaller }).Distinct().ToList();
            if (OldPython(dir)) names.Add(OldParts);
            foreach (string name in names)
            {
                if (!Exists(Path.Combine(dir, name))) continue;
                Move(Path.Combine(dir, name), Path.Combine(old, name));
                aside.Add(name);
            }
            foreach (string path in Directory.GetFileSystemEntries(fresh))
            {
                string name = Path.GetFileName(path);
                Move(path, Path.Combine(dir, name));
                placed.Add(name);
            }
        }
        catch
        {
            foreach (string name in placed) Wipe(Path.Combine(dir, name));
            foreach (string name in aside) try { Move(Path.Combine(old, name), Path.Combine(dir, name)); } catch (Exception) { }
            try { Directory.Delete(old); } catch (Exception) { }
            throw;
        }
    }

    /// A version before 3.0 is in there, with its folder of parts.
    static bool OldPython(string dir) { return Installed(dir) && File.Exists(Path.Combine(dir, OldParts, "base_library.zip")); }

    static bool Exists(string p) { return File.Exists(p) || Directory.Exists(p); }

    /// A virus scanner or the app's last breath can hold a file for a moment: try for a few seconds.
    static void Move(string from, string to)
    {
        for (int i = 0; ; i++)
        {
            try { Directory.Move(from, to); return; }      // moves files as well as folders
            catch (Exception e)
            {
                if (!(e is IOException || e is UnauthorizedAccessException) || i >= 24) throw;
                Thread.Sleep(250);
            }
        }
    }

    static void Wipe(string p)
    {
        for (int i = 0; i < 12 && Exists(p); i++)
        {
            try
            {
                if (File.Exists(p)) File.Delete(p); else Directory.Delete(p, true);
                return;
            }
            catch (Exception) { Thread.Sleep(250); }
        }
    }

    /// Copies running from THIS folder only: another one elsewhere is none of our business.
    static void CloseRunning(string dir)
    {
        string exe = Path.Combine(dir, Exe);
        foreach (Process p in Process.GetProcessesByName(Slug))
        {
            try
            {
                if (!Same(p.MainModule.FileName, exe)) continue;
                // since 3.0 it can be asked, and then it leaves no dead icon in the tray
                if (!Ask() || !p.WaitForExit(5000)) p.Kill();
                p.WaitForExit(10000);
            }
            catch (Exception) { }
            finally { p.Dispose(); }
        }
    }

    /// app/src/shell.rs listens: one name for each library.
    static bool Ask()
    {
        try
        {
            string name = "VRGalleryRustQuit" + _library.ToLowerInvariant().Replace('\\', '_').Replace('/', '_').Replace(':', '_');
            using (EventWaitHandle e = EventWaitHandle.OpenExisting(name)) return e.Set();
        }
        catch (Exception) { return false; }
    }

    static void Link(string path, string exe, string dir)
    {
        dynamic shell = Activator.CreateInstance(Type.GetTypeFromProgID("WScript.Shell", true));
        dynamic l = shell.CreateShortcut(path);
        l.TargetPath = exe;
        l.WorkingDirectory = dir;
        l.Description = "VRChat photo album";
        l.Save();
    }

    static bool LinksTo(string path, string exe)
    {
        if (!File.Exists(path)) return false;
        try
        {
            dynamic shell = Activator.CreateInstance(Type.GetTypeFromProgID("WScript.Shell", true));
            string target = shell.CreateShortcut(path).TargetPath;
            return Same(target, exe);
        }
        catch (Exception) { return false; }
    }

    static void Register(string dir, string exe)
    {
        long size = new DirectoryInfo(dir).GetFiles("*", SearchOption.AllDirectories).Sum(f => f.Length);
        string un = "\"" + Path.Combine(dir, Uninstaller) + "\"";
        using (RegistryKey k = Registry.CurrentUser.CreateSubKey(UninstallKey))
        {
            k.SetValue("DisplayName", AppName);
            k.SetValue("DisplayVersion", Version);
            k.SetValue("Publisher", AppName);
            k.SetValue("DisplayIcon", exe + ",0");
            k.SetValue("InstallLocation", dir);
            k.SetValue("UninstallString", un);
            k.SetValue("QuietUninstallString", un + " --quiet");
            k.SetValue("URLInfoAbout", "https://github.com/Erik1028/VRGallery");
            k.SetValue("NoModify", 1, RegistryValueKind.DWord);
            k.SetValue("NoRepair", 1, RegistryValueKind.DWord);
            k.SetValue("EstimatedSize", (int)(size / 1024), RegistryValueKind.DWord);
        }
    }

    // ------------------------------------------------------------------ uninstall

    public static void Uninstall(string dir, bool shortcuts, bool register)
    {
        dir = Norm(dir);
        if (!Installed(dir) || Refuse(dir) != null) throw new InvalidOperationException("VR Gallery is not installed in " + dir);
        string exe = Path.Combine(dir, Exe);
        CloseRunning(dir);
        if (shortcuts)
            foreach (string l in new[] { DesktopLink, StartLink })
                if (LinksTo(l, exe)) try { File.Delete(l); } catch (Exception) { }
        if (register)
        {
            using (RegistryKey run = Registry.CurrentUser.OpenSubKey(RunKey, true))
            {
                string cmd = run == null ? null : run.GetValue(AppName) as string;
                if (cmd != null && cmd.IndexOf(exe, StringComparison.OrdinalIgnoreCase) >= 0) run.DeleteValue(AppName, false);
            }
            string at = null;
            using (RegistryKey k = Registry.CurrentUser.OpenSubKey(UninstallKey)) at = k == null ? null : k.GetValue("InstallLocation") as string;
            if (at != null && Same(at, dir)) Registry.CurrentUser.DeleteSubKeyTree(UninstallKey, false);
        }
        if (OldPython(dir)) Wipe(Path.Combine(dir, OldParts));
        foreach (string name in new[] { OldUninstaller, Uninstaller, Exe }) Wipe(Path.Combine(dir, name));
        if (register) Wipe(BrowserDir);
        try { Directory.Delete(dir); } catch (Exception) { }      // only when nothing else is in it
        if (File.Exists(exe)) throw new IOException("Some files are still in use. Close VR Gallery and try again.");
    }

    /// A program cannot delete itself: the uninstaller goes on from a copy in the temp folder.
    static bool HopToTemp(string[] args, string dir)
    {
        string me = Assembly.GetExecutingAssembly().Location;
        if (!Same(Path.GetDirectoryName(me), dir)) return false;
        string there = Path.Combine(Path.GetTempPath(), "VRGallery-uninstall-" + Process.GetCurrentProcess().Id + ".exe");
        File.Copy(me, there, true);
        string rest = string.Join(" ", args.Select(a => "\"" + a + "\""));
        Process p = Process.Start(new ProcessStartInfo(there, rest + " --dir \"" + dir + "\" --after " + Process.GetCurrentProcess().Id) { UseShellExecute = false });
        p.Dispose();
        return true;
    }

    static string Arg(string[] args, string name)
    {
        int i = Array.IndexOf(args, name);
        return i >= 0 && i + 1 < args.Length ? args[i + 1] : null;
    }

    [STAThread]
    static int Main(string[] args)
    {
        bool quiet = args.Contains("--quiet"), links = !args.Contains("--no-shortcuts"), reg = !args.Contains("--no-register");
        string dir = Arg(args, "--dir");
        _library = Arg(args, "--library") ?? DataDir;
        Application.EnableVisualStyles();
        try
        {
            if (Arg(args, "--shot") != null)
            {
                SetupWindow w = new SetupWindow(dir ?? DefaultDir(), links, reg);
                w.Shot(Arg(args, "--shot"), int.Parse(Arg(args, "--page") ?? "0"));
                return 0;
            }
            if (HasPayload)
            {
                if (!quiet) { Application.Run(new SetupWindow(dir ?? DefaultDir(), links, reg)); return 0; }
                dir = dir ?? DefaultDir();
                Install(dir, links, links && (HasDesktopLink || !Installed(dir)), reg, delegate { });
                if (args.Contains("--launch")) Launch(dir);
                return 0;
            }

            dir = dir ?? Path.GetDirectoryName(Assembly.GetExecutingAssembly().Location);
            if (Arg(args, "--after") == null)
            {
                if (!Installed(dir)) dir = DefaultDir();
                if (!quiet && MessageBox.Show("Remove VR Gallery from this PC?\n\nYour photos are not touched, and your library -- favorites, albums, " +
                        "tags, history -- stays in\n" + DataDir + "\nfor the next time you install it.",
                        "Uninstall VR Gallery", MessageBoxButtons.YesNo, MessageBoxIcon.Question) != DialogResult.Yes) return 0;
                if (HopToTemp(args, dir)) return 0;
            }
            else
            {
                try { Process.GetProcessById(int.Parse(Arg(args, "--after"))).WaitForExit(10000); } catch (Exception) { }
            }
            Uninstall(dir, links, reg);
            if (!quiet) MessageBox.Show("VR Gallery has been removed. Your photos and your library were left alone.",
                "Uninstall VR Gallery", MessageBoxButtons.OK, MessageBoxIcon.Information);
            return 0;
        }
        catch (Exception e)
        {
            if (quiet) Console.Error.WriteLine(e.Message);
            else MessageBox.Show(e.Message, AppName, MessageBoxButtons.OK, MessageBoxIcon.Warning);
            return 1;
        }
    }

    public static void Launch(string dir)
    {
        Process.Start(new ProcessStartInfo(Path.Combine(dir, Exe)) { UseShellExecute = true, WorkingDirectory = dir });
    }
}

/// The window, in the app's own Midnight colours: where, a desktop shortcut or not, Install.
sealed class SetupWindow : Form
{
    static readonly Color Bg = Hex(0x0d0f15), Surface = Hex(0x161a26), Raised = Hex(0x1c2130), Hover = Hex(0x232939),
        Line = Hex(0x262c3d), Ink = Hex(0xe9ecf5), Dim = Hex(0x98a2b8), Blue = Hex(0x3d8bff), Cyan = Hex(0x5ad4ff), Bad = Hex(0xff6b6b);
    const int LW = 560, LH = 380;

    enum Page { Ready, Working, Done, Failed }
    Page _page = Page.Ready;
    string _dir, _error = "";
    bool _desktop;
    readonly bool _links, _reg, _update;
    double _progress;
    float _s = 1;
    string _hot = "", _down = "";
    readonly Dictionary<string, RectangleF> _hits = new Dictionary<string, RectangleF>();
    readonly Image _logo;

    static Color Hex(int rgb) { return Color.FromArgb(255, (rgb >> 16) & 255, (rgb >> 8) & 255, rgb & 255); }

    [DllImport("dwmapi.dll")] static extern int DwmSetWindowAttribute(IntPtr h, int attr, ref int v, int size);

    public SetupWindow(string dir, bool links, bool reg)
    {
        _dir = dir; _links = links; _reg = reg;
        _update = Setup.Installed(dir);
        _desktop = links && (!_update || Setup.HasDesktopLink);
        using (Stream s = Setup.Resource("logo.png")) _logo = new Bitmap(s);
        using (Stream s = Setup.Resource("app.ico")) Icon = new Icon(s);
        using (Graphics g = Graphics.FromHwnd(IntPtr.Zero)) _s = g.DpiX / 96f;
        Text = (_update ? "Update " : "Install ") + Setup.AppName;
        FormBorderStyle = FormBorderStyle.None;
        StartPosition = FormStartPosition.CenterScreen;
        BackColor = Bg;
        DoubleBuffered = true;
        ClientSize = new Size((int)(LW * _s), (int)(LH * _s));
    }

    protected override void OnHandleCreated(EventArgs e)
    {
        base.OnHandleCreated(e);
        int round = 2, dark = 1;
        try { DwmSetWindowAttribute(Handle, 33, ref round, 4); DwmSetWindowAttribute(Handle, 20, ref dark, 4); } catch (Exception) { }
    }

    // ------------------------------------------------------------------ drawing

    static Font F(float px, bool semi) { return new Font(semi ? "Segoe UI Semibold" : "Segoe UI", px, GraphicsUnit.Pixel); }

    void Say(Graphics g, string t, float x, float y, float w, float h, float px, Color c, bool semi = false, StringAlignment al = StringAlignment.Near, bool path = false)
    {
        using (Font f = F(px, semi))
        using (SolidBrush b = new SolidBrush(c))
        using (StringFormat sf = new StringFormat(path ? StringFormatFlags.NoWrap : 0))
        {
            sf.Alignment = al;
            sf.LineAlignment = StringAlignment.Center;
            sf.Trimming = path ? StringTrimming.EllipsisPath : StringTrimming.EllipsisCharacter;
            g.DrawString(t, f, b, new RectangleF(x, y, w, h), sf);
        }
    }

    static GraphicsPath Round(RectangleF r, float d)
    {
        GraphicsPath p = new GraphicsPath();
        d = Math.Min(d * 2, Math.Min(r.Width, r.Height));
        p.AddArc(r.X, r.Y, d, d, 180, 90); p.AddArc(r.Right - d, r.Y, d, d, 270, 90);
        p.AddArc(r.Right - d, r.Bottom - d, d, d, 0, 90); p.AddArc(r.X, r.Bottom - d, d, d, 90, 90);
        p.CloseFigure();
        return p;
    }

    static void Box(Graphics g, RectangleF r, float rad, Color fill, Color edge)
    {
        using (GraphicsPath p = Round(r, rad))
        using (SolidBrush b = new SolidBrush(fill))
        using (Pen pen = new Pen(edge, 1)) { g.FillPath(b, p); g.DrawPath(pen, p); }
    }

    void Button(Graphics g, string id, RectangleF r, string text, bool primary)
    {
        _hits[id] = r;
        bool hot = _hot == id, down = hot && _down == id;
        if (primary)
        {
            using (GraphicsPath p = Round(r, 10))
            using (LinearGradientBrush b = new LinearGradientBrush(r, Blue, Cyan, 20f))
            using (SolidBrush over = new SolidBrush(Color.FromArgb(down ? 40 : 28, down ? Color.Black : Color.White)))
            {
                g.FillPath(b, p);
                if (hot) g.FillPath(over, p);
            }
        }
        else Box(g, r, 10, down ? Raised : hot ? Hover : Surface, Line);
        Say(g, text, r.X, r.Y, r.Width, r.Height, 14, primary ? Color.White : Ink, true, StringAlignment.Center);
    }

    protected override void OnPaint(PaintEventArgs e)
    {
        Graphics g = e.Graphics;
        g.SmoothingMode = SmoothingMode.AntiAlias;
        g.InterpolationMode = InterpolationMode.HighQualityBicubic;
        g.TextRenderingHint = TextRenderingHint.ClearTypeGridFit;
        g.ScaleTransform(_s, _s);
        g.Clear(Bg);
        _hits.Clear();

        g.DrawImage(_logo, new RectangleF(32, 30, 64, 64));
        Say(g, Setup.AppName, 110, 30, 320, 36, 27, Ink, true);
        Say(g, "Your VRChat photos, with where and with whom  ·  " + Setup.Version, 111, 66, 400, 24, 13, Dim);

        RectangleF x = new RectangleF(LW - 46, 14, 32, 32);
        if (_page != Page.Working)
        {
            _hits["x"] = x;
            if (_hot == "x") Box(g, x, 8, Hover, Hover);
            using (Pen p = new Pen(_hot == "x" ? Ink : Dim, 1.5f))
            {
                g.DrawLine(p, x.X + 11, x.Y + 11, x.X + 21, x.Y + 21);
                g.DrawLine(p, x.X + 21, x.Y + 11, x.X + 11, x.Y + 21);
            }
        }

        if (_page == Page.Ready) Ready(g);
        else if (_page == Page.Working) Working(g);
        else Finished(g);
        using (Pen p = new Pen(Line, 1)) g.DrawRectangle(p, 0.5f, 0.5f, LW - 1, LH - 1);
    }

    void Ready(Graphics g)
    {
        RectangleF card = new RectangleF(32, 118, LW - 64, 66);
        Box(g, card, 12, Surface, Line);
        Say(g, _update ? "UPDATE THE COPY IN" : "INSTALL TO", 48, 126, 300, 20, 10.5f, Dim, true);
        Say(g, _dir, 48, 146, 350, 26, 13.5f, Ink, false, StringAlignment.Near, true);
        if (!_update) Button(g, "dir", new RectangleF(LW - 32 - 96, 133, 80, 36), "Change", false);

        if (_links)
        {
            RectangleF t = new RectangleF(32, 196, LW - 64, 46);
            _hits["desk"] = t;
            Box(g, t, 12, _hot == "desk" ? Raised : Surface, Line);
            Say(g, "Desktop shortcut", 48, 196, 300, 46, 14, Ink);
            RectangleF sw = new RectangleF(LW - 32 - 16 - 42, 207, 42, 24);
            Box(g, sw, 12, _desktop ? Blue : Hover, _desktop ? Blue : Line);
            using (SolidBrush b = new SolidBrush(Color.White)) g.FillEllipse(b, _desktop ? sw.Right - 21 : sw.X + 3, sw.Y + 3, 18, 18);
        }
        string note = _error != "" ? _error : _update
            ? "Your library and settings stay exactly as they are. VR Gallery closes while it updates."
            : "Just for you, no administrator needed. Your photos are not moved or changed.";
        Say(g, note, 32, 250, LW - 64, 44, 12.5f, _error != "" ? Bad : Dim);
        Button(g, "cancel", new RectangleF(LW - 32 - 150 - 12 - 104, LH - 72, 104, 42), "Cancel", false);
        Button(g, "go", new RectangleF(LW - 32 - 150, LH - 72, 150, 42), _update ? "Update" : "Install", true);
    }

    void Working(Graphics g)
    {
        Say(g, _update ? "Updating…" : "Installing…", 0, 176, LW, 30, 17, Ink, true, StringAlignment.Center);
        RectangleF bar = new RectangleF(120, 222, LW - 240, 8);
        Box(g, bar, 4, Raised, Raised);
        float w = Math.Max(8, (float)(bar.Width * _progress));
        RectangleF on = new RectangleF(bar.X, bar.Y, w, bar.Height);
        using (GraphicsPath p = Round(on, 4))
        using (LinearGradientBrush b = new LinearGradientBrush(bar, Blue, Cyan, 0f)) g.FillPath(b, p);
    }

    void Finished(Graphics g)
    {
        bool ok = _page == Page.Done;
        Say(g, ok ? (_update ? "VR Gallery is updated" : "VR Gallery is installed") : "That did not work", 0, 150, LW, 34, 21, Ink, true, StringAlignment.Center);
        Say(g, ok ? "It is in the Start menu. Leave it in the tray, and it remembers every session VRChat's logs forget."
                  : _error + "\nNothing was changed: what was installed before is still there.", 60, 186, LW - 120, 70, 13, ok ? Dim : Bad, false, StringAlignment.Center);
        if (ok)
        {
            Button(g, "x2", new RectangleF(LW / 2f - 6 - 120, LH - 86, 120, 42), "Close", false);
            Button(g, "open", new RectangleF(LW / 2f + 6, LH - 86, 170, 42), "Open VR Gallery", true);
        }
        else
        {
            Button(g, "x2", new RectangleF(LW / 2f - 6 - 120, LH - 86, 120, 42), "Close", false);
            Button(g, "retry", new RectangleF(LW / 2f + 6, LH - 86, 120, 42), "Try again", true);
        }
    }

    // ------------------------------------------------------------------ input

    string At(Point p)
    {
        foreach (KeyValuePair<string, RectangleF> h in _hits) if (h.Value.Contains(p.X / _s, p.Y / _s)) return h.Key;
        return "";
    }

    protected override void OnMouseMove(MouseEventArgs e)
    {
        string h = At(e.Location);
        if (h != _hot) { _hot = h; Cursor = h == "" ? Cursors.Default : Cursors.Hand; Invalidate(); }
    }

    protected override void OnMouseLeave(EventArgs e) { _hot = ""; Invalidate(); }
    protected override void OnMouseDown(MouseEventArgs e) { _down = e.Button == MouseButtons.Left ? At(e.Location) : ""; Invalidate(); }

    protected override void OnMouseUp(MouseEventArgs e)
    {
        string id = At(e.Location);
        bool hit = id != "" && id == _down;
        _down = "";
        Invalidate();
        if (hit) Do(id);
    }

    protected override bool ProcessCmdKey(ref Message m, Keys k)
    {
        if (k == Keys.Escape && _page != Page.Working) { Close(); return true; }
        if (k == Keys.Enter) { Do(_page == Page.Ready ? "go" : _page == Page.Done ? "open" : _page == Page.Failed ? "retry" : ""); return true; }
        if (k == Keys.Space && _page == Page.Ready && _links) { Do("desk"); return true; }
        return base.ProcessCmdKey(ref m, k);
    }

    protected override void WndProc(ref Message m)
    {
        base.WndProc(ref m);
        if (m.Msg == 0x84 && (int)m.Result == 1)       // the window is dragged by any empty part of it
        {
            long l = m.LParam.ToInt64();
            if (At(PointToClient(new Point((short)(l & 0xFFFF), (short)((l >> 16) & 0xFFFF)))) == "") m.Result = (IntPtr)2;
        }
    }

    protected override void OnFormClosing(FormClosingEventArgs e)
    {
        if (_page == Page.Working && e.CloseReason == CloseReason.UserClosing) e.Cancel = true;
        base.OnFormClosing(e);
    }

    void Do(string id)
    {
        if (id == "x" || id == "x2" || id == "cancel") Close();
        else if (id == "desk") { _desktop = !_desktop; Invalidate(); }
        else if (id == "dir") Choose();
        else if (id == "go" || id == "retry") Go();
        else if (id == "open")
        {
            try { Setup.Launch(_dir); } catch (Exception e) { MessageBox.Show(this, e.Message, Setup.AppName); }
            Close();
        }
    }

    void Choose()
    {
        using (FolderBrowserDialog d = new FolderBrowserDialog())
        {
            d.Description = "VR Gallery goes into its own folder inside the one you pick.";
            if (d.ShowDialog(this) != DialogResult.OK) return;
            string pick = d.SelectedPath;
            if (!string.Equals(Path.GetFileName(pick), Setup.Slug, StringComparison.OrdinalIgnoreCase)) pick = Path.Combine(pick, Setup.Slug);
            string why = Setup.Refuse(pick);
            _error = why ?? "";
            if (why == null) _dir = pick;
            Invalidate();
        }
    }

    void Go()
    {
        _page = Page.Working; _progress = 0; _error = ""; _hot = "";
        Invalidate();
        Thread t = new Thread(delegate()
        {
            string err = null;
            int last = -1;
            try
            {
                Setup.Install(_dir, _links, _desktop, _reg, delegate(double p)
                {
                    int step = (int)(p * 200);
                    if (step == last) return;
                    last = step;
                    BeginInvoke((Action)delegate { _progress = p; Invalidate(); });
                });
            }
            catch (Exception e) { err = e.Message; }
            BeginInvoke((Action)delegate { _page = err == null ? Page.Done : Page.Failed; _error = err ?? ""; Invalidate(); });
        });
        t.IsBackground = true;
        t.SetApartmentState(ApartmentState.STA);       // the shortcuts are made through COM
        t.Start();
    }

    /// One page drawn to a file, for looking at it without installing anything.
    public void Shot(string file, int page)
    {
        _page = (Page)page;
        if (_page == Page.Working) _progress = 0.6;
        if (_page == Page.Failed) _error = "The disk is full.";
        using (Bitmap b = new Bitmap(ClientSize.Width, ClientSize.Height))
        {
            using (Graphics g = Graphics.FromImage(b)) OnPaint(new PaintEventArgs(g, new Rectangle(Point.Empty, ClientSize)));
            b.Save(file);
        }
    }
}
