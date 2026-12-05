using System;
using System.Collections.Generic;
using System.Linq;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Navigation;
using ReaderApp.Models;
using ReaderApp.Services;
using ReaderApp.ViewModels;
using Windows.Storage.Pickers;

namespace ReaderApp.Views;

public sealed partial class LibraryPage : Page
{
    public LibraryViewModel ViewModel { get; } = new();
    private List<BookItem> _allBooks = new();

    public LibraryPage()
    {
        InitializeComponent();
        BooksGrid.ItemsSource = ViewModel.Books;
    }

    protected override async void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        await ReloadAsync();
    }

    private async Task ReloadAsync()
    {
        try
        {
            BusyRing.Visibility = Visibility.Visible;
            BusyRing.IsActive = true;
            await ViewModel.ReloadAsync();
            _allBooks = ViewModel.Books.ToList();
            ApplyFilter();
        }
        catch (NativeException ex)
        {
            await Dialogs.ShowErrorAsync(XamlRoot, "书架加载失败", ex.Message);
        }
        finally
        {
            BusyRing.IsActive = false;
            BusyRing.Visibility = Visibility.Collapsed;
        }
    }

    private void UpdateEmptyState()
    {
        if (ViewModel.Books.Count > 0)
        {
            EmptyState.Visibility = Visibility.Collapsed;
            return;
        }
        EmptyState.Visibility = Visibility.Visible;
        var searching = !string.IsNullOrWhiteSpace(SearchBox.Text);
        EmptyTitle.Text = searching ? "没有找到匹配的书籍" : "书架还是空的";
        EmptyHint.Text = searching
            ? "换个关键词试试，或清空搜索框"
            : "点击右上角“导入 EPUB”添加第一本书";
    }

    private void SearchBox_TextChanged(object sender, TextChangedEventArgs e)
    {
        ApplyFilter();
    }

    /// <summary>Esc 清空搜索；Enter 打开第一条结果。</summary>
    private void SearchBox_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key == Windows.System.VirtualKey.Escape)
        {
            e.Handled = true;
            SearchBox.Text = string.Empty;
        }
        else if (e.Key == Windows.System.VirtualKey.Enter)
        {
            e.Handled = true;
            var first = ViewModel.Books.FirstOrDefault();
            if (first is not null)
            {
                Frame.Navigate(typeof(ReaderPage), first.Id);
            }
        }
    }

    private void ApplyFilter()
    {
        if (_allBooks.Count == 0 && ViewModel.Books.Count == 0)
        {
            UpdateEmptyState();
            return;
        }
        var query = SearchBox.Text.Trim();
        var filtered = string.IsNullOrEmpty(query)
            ? _allBooks
            : _allBooks.Where(book =>
                    book.Title.Contains(query, StringComparison.OrdinalIgnoreCase)
                    || book.AuthorText.Contains(query, StringComparison.OrdinalIgnoreCase))
                .ToList();
        ViewModel.Books.Clear();
        foreach (var book in filtered)
        {
            ViewModel.Books.Add(book);
        }
        UpdateEmptyState();
    }

    private async void Import_Click(object sender, RoutedEventArgs e)
    {
        if (App.MainWindow is null)
        {
            return;
        }

        var picker = new FileOpenPicker();
        WinRT.Interop.InitializeWithWindow.Initialize(
            picker,
            WinRT.Interop.WindowNative.GetWindowHandle(App.MainWindow));
        picker.FileTypeFilter.Add(".epub");
        var file = await picker.PickSingleFileAsync();
        if (file is null)
        {
            return;
        }

        try
        {
            ImportButton.IsEnabled = false;
            BusyRing.Visibility = Visibility.Visible;
            BusyRing.IsActive = true;
            var book = await Task.Run(() => ReaderNative.ImportBook(file.Path));
            await ReloadAsync();
            await Dialogs.ShowInfoAsync(
                XamlRoot,
                "导入成功",
                $"《{book.Title}》已加入书架，共 {book.ChapterCount} 章。");
        }
        catch (NativeException ex)
        {
            await Dialogs.ShowErrorAsync(XamlRoot, "导入失败", ex.Message);
        }
        catch (Exception ex)
        {
            await Dialogs.ShowErrorAsync(XamlRoot, "导入失败", ex.Message);
        }
        finally
        {
            ImportButton.IsEnabled = true;
            BusyRing.IsActive = false;
            BusyRing.Visibility = Visibility.Collapsed;
        }
    }

    private void BooksGrid_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        // 键盘无障碍：方向键移动焦点到卡片后，Enter/Space 打开书。
        if (e.Key != Windows.System.VirtualKey.Enter && e.Key != Windows.System.VirtualKey.Space)
        {
            return;
        }
        if (Microsoft.UI.Xaml.Input.FocusManager.GetFocusedElement(XamlRoot) is GridViewItem item
            && item.Content is BookItem book)
        {
            e.Handled = true;
            Frame.Navigate(typeof(ReaderPage), book.Id);
        }
    }

    private void BooksGrid_ItemClick(object sender, ItemClickEventArgs e)
    {
        if (e.ClickedItem is BookItem book)
        {
            Frame.Navigate(typeof(ReaderPage), book.Id);
        }
    }

    private void BooksGrid_RightTapped(object sender, RightTappedRoutedEventArgs e)
    {
        if ((e.OriginalSource as FrameworkElement)?.DataContext is not BookItem book)
        {
            return;
        }

        var flyout = new MenuFlyout();
        var deleteItem = new MenuFlyoutItem { Text = $"删除《{book.Title}》" };
        deleteItem.Click += async (_, _) => await DeleteBookAsync(book);
        flyout.Items.Add(deleteItem);
        flyout.ShowAt(BooksGrid, e.GetPosition(BooksGrid));
        e.Handled = true;
    }

    private async Task DeleteBookAsync(BookItem book)
    {
        var dialog = new ContentDialog
        {
            XamlRoot = XamlRoot,
            Title = "删除确认",
            Content = $"确定要从书架删除《{book.Title}》吗？阅读进度也会一并删除。",
            PrimaryButtonText = "删除",
            CloseButtonText = "取消",
            DefaultButton = ContentDialogButton.Close,
        };
        if (await dialog.ShowAsync() != ContentDialogResult.Primary)
        {
            return;
        }

        try
        {
            await Task.Run(() => ReaderNative.DeleteBook(book.Id));
            await ReloadAsync();
        }
        catch (NativeException ex)
        {
            await Dialogs.ShowErrorAsync(XamlRoot, "删除失败", ex.Message);
        }
        catch (Exception ex)
        {
            await Dialogs.ShowErrorAsync(XamlRoot, "删除失败", ex.Message);
        }
    }

    // ---------------- 内嵌 WebUI（浏览器版） ----------------

    private async void WebUi_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            var status = await Task.Run(ReaderNative.GetWebUiStatus);
            if (status.Running)
            {
                await ShowWebUiRunningAsync(status);
                return;
            }

            var lanCheck = new CheckBox
            {
                Content = "允许手机/平板访问（同一局域网，仅可信网络使用）",
                IsChecked = false,
            };
            AutomationProperties.SetName(lanCheck, "允许局域网访问");
            var panel = new StackPanel { Spacing = 10, MaxWidth = 460 };
            panel.Children.Add(new TextBlock
            {
                TextWrapping = TextWrapping.Wrap,
                Text =
                    "浏览器版会直接在 ReaderApp 进程内启动，不需要脚本或额外程序。\n" +
                    "默认只允许本机浏览器访问；勾选后同一 Wi‑Fi 的手机/平板也能打开（会显示局域网地址）。",
            });
            panel.Children.Add(lanCheck);

            var dialog = new ContentDialog
            {
                XamlRoot = XamlRoot,
                Title = "浏览器版（WebUI）",
                Content = panel,
                PrimaryButtonText = "启动并打开浏览器",
                CloseButtonText = "取消",
                DefaultButton = ContentDialogButton.Primary,
            };
            if (await dialog.ShowAsync() != ContentDialogResult.Primary)
            {
                return;
            }

            var host = lanCheck.IsChecked == true ? "0.0.0.0" : "127.0.0.1";
            WebUiInfoDto started;
            try
            {
                started = await Task.Run(() => ReaderNative.StartWebUi(host, 8757));
            }
            catch (NativeException ex)
            {
                await Dialogs.ShowErrorAsync(XamlRoot, "启动浏览器版失败", ex.Message);
                return;
            }

            OpenInBrowser(started.Url);
            await ShowWebUiRunningAsync(new WebUiStatusDto
            {
                Running = true,
                Host = started.Host,
                Port = started.Port,
                Url = started.Url,
                LanUrl = started.LanUrl,
            });
        }
        catch (NativeException ex)
        {
            await Dialogs.ShowErrorAsync(XamlRoot, "浏览器版", ex.Message);
        }
        catch (Exception ex)
        {
            await Dialogs.ShowErrorAsync(XamlRoot, "浏览器版", ex.Message);
        }
    }

    private async Task ShowWebUiRunningAsync(WebUiStatusDto status)
    {
        while (true)
        {
            var chapterText = new TextBlock
            {
                TextWrapping = TextWrapping.Wrap,
                Opacity = 0.72,
                FontSize = 12,
                Text = "等待浏览器开始朗读…",
            };
            var stateText = new TextBlock
            {
                TextWrapping = TextWrapping.Wrap,
                FontWeight = Microsoft.UI.Text.FontWeights.SemiBold,
                Text = "—",
            };
            var progressBar = new ProgressBar
            {
                Minimum = 0,
                Maximum = 1,
                Value = 0,
                Visibility = Visibility.Collapsed,
            };
            var synthText = new TextBlock
            {
                TextWrapping = TextWrapping.Wrap,
                Opacity = 0.8,
                FontSize = 12,
                Text = "合成进度：—",
            };
            var readingText = new TextBlock
            {
                TextWrapping = TextWrapping.Wrap,
                Opacity = 0.9,
                MaxWidth = 480,
                Text = "",
            };

            var panel = new StackPanel { Spacing = 8, MaxWidth = 480 };
            panel.Children.Add(new TextBlock
            {
                TextWrapping = TextWrapping.Wrap,
                Text = "浏览器版正在运行（在 ReaderApp 进程内）。",
            });
            panel.Children.Add(new TextBlock
            {
                TextWrapping = TextWrapping.Wrap,
                Text = $"本机地址：{status.Url}",
            });
            if (!string.IsNullOrWhiteSpace(status.LanUrl))
            {
                panel.Children.Add(new TextBlock
                {
                    TextWrapping = TextWrapping.Wrap,
                    Text = $"手机/平板：{status.LanUrl}（需与电脑同一局域网）",
                });
            }
            else
            {
                panel.Children.Add(new TextBlock
                {
                    TextWrapping = TextWrapping.Wrap,
                    Text = "手机访问：先「停止服务」，再重新点击「浏览器版」并勾选局域网选项。",
                    Opacity = 0.72,
                });
            }
            panel.Children.Add(new TextBlock
            {
                Text = "实时状态（来自浏览器页面）",
                Margin = new Thickness(0, 8, 0, 0),
                Opacity = 0.72,
                FontSize = 12,
            });
            panel.Children.Add(chapterText);
            panel.Children.Add(stateText);
            panel.Children.Add(progressBar);
            panel.Children.Add(synthText);
            panel.Children.Add(readingText);

            void Refresh()
            {
                try
                {
                    var playback = ReaderNative.GetWebUiPlaybackStatus();
                    UpdatePlaybackUi(playback, chapterText, stateText, readingText, progressBar, synthText);
                }
                catch
                {
                    stateText.Text = "（状态读取失败）";
                }
            }

            Refresh();
            var timer = DispatcherQueue.GetForCurrentThread().CreateTimer();
            timer.Interval = TimeSpan.FromMilliseconds(700);
            timer.Tick += (_, _) => Refresh();
            timer.Start();

            var dialog = new ContentDialog
            {
                XamlRoot = XamlRoot,
                Title = "浏览器版运行中",
                Content = panel,
                PrimaryButtonText = "打开浏览器",
                SecondaryButtonText = "停止服务",
                CloseButtonText = "关闭",
                DefaultButton = ContentDialogButton.Primary,
            };
            ContentDialogResult result;
            try
            {
                result = await dialog.ShowAsync();
            }
            finally
            {
                timer.Stop();
            }
            if (result == ContentDialogResult.Primary)
            {
                OpenInBrowser(status.Url ?? "");
                continue;
            }
            if (result == ContentDialogResult.Secondary)
            {
                try
                {
                    await Task.Run(ReaderNative.StopWebUi);
                }
                catch (Exception ex)
                {
                    await Dialogs.ShowErrorAsync(XamlRoot, "停止浏览器版失败", ex.Message);
                }
                return;
            }
            return;
        }
    }

    /// <summary>把浏览器页面回报的状态显示到「浏览器版运行中」对话框。</summary>
    private static void UpdatePlaybackUi(
        Models.WebUiPlaybackDto? playback,
        TextBlock chapterText,
        TextBlock stateText,
        TextBlock readingText,
        ProgressBar progressBar,
        TextBlock synthText)
    {
        if (playback is null || string.IsNullOrWhiteSpace(playback.State))
        {
            chapterText.Text = "等待浏览器开始朗读…";
            stateText.Text = "—";
            readingText.Text = "";
            progressBar.Visibility = Visibility.Collapsed;
            synthText.Text = "合成进度：—";
            return;
        }

        var book = playback.BookTitle ?? "";
        var chapter = playback.ChapterTitle ?? "";
        chapterText.Text = book.Length > 0
            ? (chapter.Length > 0 ? $"{book} · {chapter}" : book)
            : "（浏览器页面未打开书）";

        var stale = false;
        if (playback.UpdatedAt > 0)
        {
            var age = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds() - playback.UpdatedAt;
            stale = age > 15000 &&
                    playback.State is "playing" or "synth" or "needs-gesture" or "buffering";
        }

        if (stale)
        {
            stateText.Text = "浏览器页面已停止更新（可能已关闭或切走）";
            readingText.Text = "";
        }
        else
        {
            stateText.Text = playback.State switch
            {
                "synth" => playback.SynthTotal > 0
                    ? $"正在合成语音：{playback.SynthDone}/{playback.SynthTotal}"
                    : "正在合成语音…",
                "playing" => "正在朗读",
                "buffering" => playback.SynthTotal > 0
                    ? $"缓冲中：已合成 {playback.SynthDone}/{playback.SynthTotal}，等待下一段…"
                    : "缓冲中：等待下一段合成…",
                "paused" => "已暂停",
                "needs-gesture" => "等待在浏览器里点「▶ 点击播放」",
                "stopped" => "已停止",
                "error" => $"朗读出错：{playback.Error ?? "未知错误"}",
                _ => playback.State,
            };
            var text = (playback.CurrentText ?? "").Replace("\r", " ").Replace("\n", " ").Trim();
            if (text.Length > 180)
            {
                text = text[..180] + "…";
            }
            readingText.Text = playback.State switch
            {
                "playing" => $"正在朗读：{text}",
                "buffering" => text.Length > 0 ? $"缓冲前最后一句：{text}" : "",
                "paused" => $"已暂停在：{text}",
                "synth" => text.Length > 0 ? $"已合成，准备朗读：{text}" : "",
                _ => "",
            };
        }

        if (playback.SynthTotal > 0)
        {
            progressBar.Visibility = Visibility.Visible;
            progressBar.Maximum = playback.SynthTotal;
            progressBar.Value = Math.Clamp(playback.SynthDone, 0, playback.SynthTotal);
            var percent = playback.SynthDone * 100 / Math.Max(1, playback.SynthTotal);
            synthText.Text = $"合成进度：{playback.SynthDone}/{playback.SynthTotal}（{percent}%）";
        }
        else
        {
            progressBar.Visibility = Visibility.Collapsed;
            synthText.Text = "合成进度：—";
        }
    }

    private static void OpenInBrowser(string url)
    {
        if (string.IsNullOrWhiteSpace(url))
        {
            return;
        }
        // 自动化测试/无桌面环境时可通过环境变量关闭自动打开浏览器，只启动服务。
        if (Environment.GetEnvironmentVariable("READER_WEBUI_NO_BROWSER") == "1")
        {
            return;
        }
        try
        {
            System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo(url)
            {
                UseShellExecute = true,
            });
        }
        catch
        {
            // 没有默认浏览器时忽略，URL 已在对话框中显示。
        }
    }
}
