using System;
using System.IO;
using System.Linq;
using Microsoft.UI.Xaml;

namespace ReaderApp;

public partial class App : Application
{
    public static MainWindow? MainWindow { get; private set; }

    public App()
    {
        InitializeComponent();
        // 崩溃诊断：把未处理异常写入 %LOCALAPPDATA%\ReaderApp\crash.log，便于定位闪退。
        UnhandledException += (_, args) =>
        {
            LogCrash("XamlUnhandled", args.Exception);
            // 不吞掉异常，保持系统默认的崩溃行为，避免带着损坏状态继续运行。
        };
        AppDomain.CurrentDomain.UnhandledException += (_, args) =>
            LogCrash("AppDomain", args.ExceptionObject as Exception);
        TaskScheduler.UnobservedTaskException += (_, args) =>
        {
            LogCrash("UnobservedTask", args.Exception);
            args.SetObserved();
        };
    }

    protected override void OnLaunched(LaunchActivatedEventArgs args)
    {
        LogSession("start");
        try
        {
            MainWindow = new MainWindow();
            MainWindow.Activate();
        }
        catch (Exception ex)
        {
            LogCrash("OnLaunched", ex);
            throw;
        }
    }

    /// <summary>
    /// 会话标记：正常关闭会写 exit；下次启动发现上次没有 exit，说明进程异常终止（闪退/被杀），
    /// 会写入一条“previous session ended abnormally”便于定位。
    /// </summary>
    public static void LogSession(string phase)
    {
        try
        {
            var dir = Path.Combine(
                Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
                "ReaderApp");
            Directory.CreateDirectory(dir);
            var path = Path.Combine(dir, "session.log");
            if (phase == "start" && File.Exists(path))
            {
                var last = File.ReadLines(path).LastOrDefault();
                if (!string.IsNullOrEmpty(last) && last.Contains(" start "))
                {
                    File.AppendAllText(
                        path,
                        $"[{DateTime.Now:yyyy-MM-dd HH:mm:ss}] previous session ended abnormally (no exit marker){Environment.NewLine}");
                }
            }
            File.AppendAllText(
                path,
                $"[{DateTime.Now:yyyy-MM-dd HH:mm:ss}] {phase} pid={Environment.ProcessId}{Environment.NewLine}");
        }
        catch
        {
            // 会话日志失败不影响使用。
        }
    }

    public static void LogCrash(string source, Exception? exception)
    {
        try
        {
            var dir = Path.Combine(
                Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
                "ReaderApp");
            Directory.CreateDirectory(dir);
            var path = Path.Combine(dir, "crash.log");
            var text = $"[{DateTime.Now:yyyy-MM-dd HH:mm:ss.fff}] {source}{Environment.NewLine}" +
                       $"{exception}{Environment.NewLine}{new string('-', 80)}{Environment.NewLine}";
            File.AppendAllText(path, text);
        }
        catch
        {
            // 记录崩溃日志失败时忽略，不能影响正常流程。
        }
    }
}
