using System;
using System.IO;
using Microsoft.UI.Xaml;
using ReaderApp.Views;
using Windows.Graphics;

namespace ReaderApp;

public sealed partial class MainWindow : Window
{
    public MainWindow()
    {
        InitializeComponent();
        Title = "拾页阅读";

        try
        {
            AppWindow.Resize(new SizeInt32(1200, 820));
        }
        catch
        {
            // 某些远程桌面/精简环境不支持调整大小，忽略即可。
        }

        try
        {
            var iconPath = Path.Combine(AppContext.BaseDirectory, "Assets", "AppIcon.ico");
            if (File.Exists(iconPath))
            {
                AppWindow.SetIcon(iconPath);
            }
        }
        catch
        {
            // 图标加载失败不影响主流程。
        }

        RootFrame.Navigate(typeof(LibraryPage));
        Closed += OnClosed;
    }

    private void OnClosed(object sender, WindowEventArgs args)
    {
        try
        {
            // 关闭应用时一并停止内嵌 WebUI（同一进程内运行）。
            try
            {
                ReaderApp.Services.ReaderNative.StopWebUi();
            }
            catch
            {
                // 停止失败不影响应用退出。
            }
            if (RootFrame.Content is ReaderPage reader)
            {
                reader.SaveImmediately();
                reader.DisposeTts();
            }
        }
        catch (Exception ex)
        {
            // 关闭窗口时的清理异常不能向外抛，否则会变成进程崩溃。
            App.LogCrash("MainWindow.OnClosed", ex);
        }
        finally
        {
            App.LogSession("exit");
        }
    }
}
