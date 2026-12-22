// LZ Streamer für Windows: startet den Dienst ohne Konsolenfenster und zeigt ein Symbol im
// Infobereich (Oberfläche öffnen, Streamer beenden). Gegenstück zu packaging/Launcher.swift.
// Gebaut mit dem csc.exe des .NET Framework 4.x, das auf jedem Windows 10/11 vorhanden ist.
using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Net.Sockets;
using System.Runtime.InteropServices;
using System.Threading;
using System.Windows.Forms;

static class Launcher
{
    const string Url = "http://127.0.0.1:4200/";
    static Process service;
    static NotifyIcon tray;
    static bool stopping;

    [DllImport("kernel32.dll")] static extern bool AttachConsole(uint pid);
    [DllImport("kernel32.dll")] static extern bool FreeConsole();
    [DllImport("kernel32.dll")] static extern bool SetConsoleCtrlHandler(IntPtr handler, bool add);
    [DllImport("kernel32.dll")] static extern bool GenerateConsoleCtrlEvent(uint ev, uint group);

    [STAThread]
    static void Main()
    {
        bool first;
        using (var mutex = new Mutex(true, "LZStreamerLauncher", out first))
        {
            // Läuft der Streamer schon, nur die Oberfläche öffnen.
            if (!first || PortBusy()) { OpenUi(); return; }
            Application.EnableVisualStyles();
            string dir = AppDomain.CurrentDomain.BaseDirectory;
            var info = new ProcessStartInfo(Path.Combine(dir, "bin", "lz-streamer.exe"))
            {
                UseShellExecute = false,
                CreateNoWindow = true,
                WorkingDirectory = Path.Combine(dir, "bin"),
                RedirectStandardError = true,
            };
            try { service = Process.Start(info); }
            catch (Exception e) { Fail("Der Dienst ließ sich nicht starten: " + e.Message); return; }
            var errors = new System.Text.StringBuilder();
            service.ErrorDataReceived += (s, e) => { if (e.Data != null) lock (errors) { if (errors.Length < 4000) errors.AppendLine(e.Data); } };
            service.BeginErrorReadLine();
            service.EnableRaisingEvents = true;
            service.Exited += (s, e) =>
            {
                if (stopping) return;
                string text; lock (errors) text = errors.ToString();
                string reason = text.Contains("belegt") || text.Contains("10048")
                    ? "Port 4200 ist belegt. Läuft LZ Streamer schon an anderer Stelle?"
                    : "Der Dienst wurde beendet (Code " + service.ExitCode + ").";
                tray.Visible = false;
                Fail(reason);
                Application.Exit();
            };

            var menu = new ContextMenuStrip();
            menu.Items.Add("Oberfläche öffnen", null, (s, e) => OpenUi());
            menu.Items.Add("Streamer beenden", null, (s, e) => Quit());
            tray = new NotifyIcon
            {
                Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath),
                Text = "LZ Streamer",
                ContextMenuStrip = menu,
                Visible = true,
            };
            tray.DoubleClick += (s, e) => OpenUi();
            Application.Run();
        }
    }

    static bool PortBusy()
    {
        try { using (var c = new TcpClient()) { return c.ConnectAsync("127.0.0.1", 4200).Wait(300) && c.Connected; } }
        catch { return false; }
    }

    static void OpenUi()
    {
        try { Process.Start(new ProcessStartInfo(Url) { UseShellExecute = true }); } catch { }
    }

    static void Fail(string reason)
    {
        MessageBox.Show(reason, "LZ Streamer konnte nicht starten", MessageBoxButtons.OK, MessageBoxIcon.Warning);
    }

    // Strg+C an die (unsichtbare) Konsole des Dienstes: er beendet Kanäle und Aufnahmen sauber.
    static void Quit()
    {
        stopping = true;
        tray.Visible = false;
        if (service != null && !service.HasExited)
        {
            if (AttachConsole((uint)service.Id))
            {
                SetConsoleCtrlHandler(IntPtr.Zero, true);
                GenerateConsoleCtrlEvent(0, 0);
                FreeConsole();
            }
            if (!service.WaitForExit(8000))
            {
                try { Process.Start(new ProcessStartInfo("taskkill", "/T /F /PID " + service.Id) { CreateNoWindow = true, UseShellExecute = false }).WaitForExit(); }
                catch { }
            }
        }
        Application.Exit();
    }
}
