using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Documents;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Navigation;
using ReaderApp.Models;
using ReaderApp.Services;
using ReaderApp.ViewModels;
using Windows.Foundation;
using Windows.Media.Playback;
using Windows.UI;

namespace ReaderApp.Views;

public sealed partial class ReaderPage : Page
{
    private readonly ReaderViewModel _viewModel = new();
    private readonly TtsService _tts = new();
    private readonly DispatcherQueueTimer _saveTimer;
    private readonly List<TextBlock> _blocks = new();
    private readonly List<int> _offsets = new();
    private int _totalChars;
    private List<VoiceDto> _voices = new();
    private bool _ttsReady;
    private bool _ttsBusy;
    private bool _multiVoice;
    private CancellationTokenSource? _speakCts;
    private bool _synthesizing;
    private CancellationTokenSource? _prefetchCts;
    private bool _prefetchActive;
    private int _prefetchChapterIndex = -1;
    private TtsMode _ttsMode = TtsMode.None;
    private readonly SolidColorBrush _trackingBrush = new(Color.FromArgb(96, 255, 214, 102));
    private readonly SolidColorBrush _searchBrush = new(Color.FromArgb(112, 100, 170, 255));
    private readonly List<(TextBlock Block, TextHighlighter Highlighter)> _searchHighlights = new();
    private int _ttsBaseOffset;
    private int _lastSpokenOffset;
    private int _lastSpokenChapter = -1;
    private int _resumeOffset;
    private int _resumeChapter = -1;
    private int _trackingGeneration;
    private int _pageEndBlock = -1;
    private ReaderSettingsDto _readerSettings = new();
    private readonly SolidColorBrush _wordBrush = new(Color.FromArgb(120, 255, 196, 64));
    private int _wordSegmentStart;
    private int _wordSegmentLength;
    private double _wordSegmentDuration;
    private double _wordProgress;
    private int _lastHighlightStart = -1;
    private int _lastHighlightLength = -1;
    private readonly List<BookmarkDto> _bookmarks = new();
    private DateTime _lastFollowSave = DateTime.MinValue;
    private List<SearchResultDto> _searchResults = new();
    private int _searchResultIndex = -1;

    private enum TtsMode
    {
        None,
        Page,
        Chapter,
    }

    public ReaderPage()
    {
        InitializeComponent();

        _saveTimer = DispatcherQueue.CreateTimer();
        _saveTimer.Interval = TimeSpan.FromSeconds(2);
        _saveTimer.IsRepeating = false;
        _saveTimer.Tick += async (_, _) => await SaveProgressAsync();

        _tts.PlaybackEnded += OnPlaybackEnded;
        _tts.PlaybackFailed += OnPlaybackFailed;
        _tts.TextPositionChanged += OnTtsTextPositionChanged;
        _tts.PlaybackStarted += OnTtsPlaybackStarted;
        _tts.SetSpeed(SpeedSlider.Value);

        KeyDown += ReaderPage_KeyDown;
    }

    /// <summary>键盘快捷键：Ctrl+F 搜索、F3/Shift+F3 命中导航、空格暂停/继续、方向键/PageUp/PageDown 滚动、Esc 清除高亮。</summary>
    private void ReaderPage_KeyDown(object sender, Microsoft.UI.Xaml.Input.KeyRoutedEventArgs e)
    {
        var ctrl = Microsoft.UI.Input.InputKeyboardSource
            .GetKeyStateForCurrentThread(Windows.System.VirtualKey.Control)
            .HasFlag(Windows.UI.Core.CoreVirtualKeyStates.Down);
        var shift = Microsoft.UI.Input.InputKeyboardSource
            .GetKeyStateForCurrentThread(Windows.System.VirtualKey.Shift)
            .HasFlag(Windows.UI.Core.CoreVirtualKeyStates.Down);
        switch (e.Key)
        {
            case Windows.System.VirtualKey.F when ctrl:
                e.Handled = true;
                Search_Click(this, new RoutedEventArgs());
                break;
            case Windows.System.VirtualKey.F3:
                e.Handled = true;
                _ = MoveSearchResultAsync(shift ? -1 : 1);
                break;
            case Windows.System.VirtualKey.Space:
                if (_ttsBusy)
                {
                    e.Handled = true;
                    Pause_Click(this, new RoutedEventArgs());
                }
                break;
            case Windows.System.VirtualKey.Escape:
                if (TocSplit.IsPaneOpen)
                {
                    TocSplit.IsPaneOpen = false;
                    e.Handled = true;
                }
                else if (_searchHighlights.Count > 0)
                {
                    ClearSearchHighlight();
                    TtsStatusText.Text = "已清除搜索高亮";
                    e.Handled = true;
                }
                break;
            case Windows.System.VirtualKey.Left:
                ScrollBy(-ReaderScroll.ViewportHeight * 0.8);
                e.Handled = true;
                break;
            case Windows.System.VirtualKey.Right:
                ScrollBy(ReaderScroll.ViewportHeight * 0.8);
                e.Handled = true;
                break;
            case Windows.System.VirtualKey.PageUp:
                ScrollBy(-ReaderScroll.ViewportHeight * 0.9);
                e.Handled = true;
                break;
            case Windows.System.VirtualKey.PageDown:
                ScrollBy(ReaderScroll.ViewportHeight * 0.9);
                e.Handled = true;
                break;
        }
    }

    private void ScrollBy(double delta)
    {
        var target = ReaderScroll.VerticalOffset + delta;
        ReaderScroll.ChangeView(null, Math.Max(0, target), null, false);
    }

    private void SpeedSlider_ValueChanged(
        object sender,
        Microsoft.UI.Xaml.Controls.Primitives.RangeBaseValueChangedEventArgs e)
    {
        if (SpeedValueText is not null)
        {
            SpeedValueText.Text = $"{e.NewValue:0.0}×";
        }
        _tts.SetSpeed(e.NewValue);
        if (!_ttsBusy && TtsStatusText is not null && _ttsReady)
        {
            TtsStatusText.Text = $"朗读就绪 · 语速 {e.NewValue:0.0}×";
        }
    }

    protected override async void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        if (e.Parameter is not string bookId || string.IsNullOrWhiteSpace(bookId))
        {
            return;
        }

        try
        {
            await _viewModel.LoadBookAsync(bookId);
            BookTitleText.Text = _viewModel.BookTitle;
            await LoadReaderSettingsAsync();
            await LoadTocAsync();
            _ = LoadBookmarksAsync();

            var progress = await _viewModel.LoadProgressAsync();
            var index = progress.ChapterIndex;
            if (_viewModel.Chapters.Count > 0)
            {
                index = Math.Clamp(index, 0, _viewModel.Chapters.Count - 1);
            }
            else
            {
                index = 0;
            }

            await LoadChapterAsync(index);
            // 等布局完成后再恢复滚动位置。
            await Task.Delay(120);
            RestoreOffset(progress.CharOffset);
            await LoadVoicesAsync();
        }
        catch (NativeException ex)
        {
            await Dialogs.ShowErrorAsync(XamlRoot, "打开书籍失败", ex.Message);
        }
        catch (Exception ex)
        {
            await Dialogs.ShowErrorAsync(XamlRoot, "打开书籍失败", ex.Message);
        }
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        base.OnNavigatedFrom(e);
        _speakCts?.Cancel();
        CancelPrefetch();
        ClearTrackingHighlight();
        ClearSearchHighlight();
        _saveTimer.Stop();
        SaveImmediately();
        _tts.Stop();
    }

    /// <summary>窗口关闭前同步保存当前阅读位置。</summary>
    public void SaveImmediately()
    {
        _saveTimer.Stop();
        if (string.IsNullOrEmpty(_viewModel.BookId))
        {
            return;
        }
        try
        {
            // 跟读模式下优先保存最后朗读位置，其余情况保存视口位置。
            var offset = _readerSettings.FollowTts
                         && _lastSpokenChapter == _viewModel.ChapterIndex
                         && _lastSpokenOffset > 0
                ? _lastSpokenOffset
                : ComputeViewportOffset();
            ReaderNative.SaveProgress(
                _viewModel.BookId,
                _viewModel.ChapterIndex,
                offset);
        }
        catch
        {
            // 关闭窗口时保存失败不打扰用户。
        }
    }

    public void DisposeTts()
    {
        CancelPrefetch();
        ClearTrackingHighlight();
        _tts.Dispose();
    }

    // ---------------- 章节与阅读位置 ----------------

    private async Task LoadChapterAsync(int index)
    {
        _speakCts?.Cancel();
        CancelPrefetch();
        ClearTrackingHighlight();
        ClearSearchHighlight();
        _ttsMode = TtsMode.None;
        _lastSpokenChapter = -1;
        _resumeOffset = 0;
        _resumeChapter = -1;
        await _viewModel.LoadChapterAsync(index);
        ChapterTitleText.Text = _viewModel.ChapterTitle;
        BuildParagraphs(_viewModel.Chapter?.Paragraphs ?? new List<string>());
        UpdateChapterButtons();
        ReaderScroll.ChangeView(null, 0, null, true);
        TocSplit.IsPaneOpen = false;
    }

    private void BuildParagraphs(IReadOnlyList<string> paragraphs)
    {
        ParagraphPanel.Children.Clear();
        _blocks.Clear();
        _offsets.Clear();

        var offset = 0;
        for (var index = 0; index < paragraphs.Count; index++)
        {
            var paragraph = paragraphs[index];
            var block = new TextBlock
            {
                Text = paragraph,
                TextWrapping = TextWrapping.Wrap,
                IsTextSelectionEnabled = true,
                Tag = offset,
            };
            ApplyBlockStyle(block);
            AttachParagraphMenu(block, index);
            ParagraphPanel.Children.Add(block);
            _blocks.Add(block);
            _offsets.Add(offset);
            offset += paragraph.Length + 2;
        }
        _totalChars = offset;
    }

    private void ApplyBlockStyle(TextBlock block)
    {
        block.FontFamily = new FontFamily(_readerSettings.FontFamily);
        block.FontSize = _readerSettings.FontSize;
        block.LineHeight = _readerSettings.LineHeight;
        block.Margin = new Thickness(0, 0, 0, Math.Max(8, _readerSettings.FontSize * 0.8));
        block.Foreground = _textBrush;
    }

    /// <summary>正文右键菜单：从这里开始朗读 / 添加书签 / 复制本段。</summary>
    private void AttachParagraphMenu(TextBlock block, int blockIndex)
    {
        var flyout = new MenuFlyout();
        var speakItem = new MenuFlyoutItem { Text = "从这里开始朗读" };
        AutomationProperties.SetName(speakItem, $"从第 {blockIndex + 1} 段开始朗读");
        speakItem.Click += async (_, _) => await SpeakFromBlockAsync(blockIndex);
        var bookmarkItem = new MenuFlyoutItem { Text = "在本段添加书签" };
        bookmarkItem.Click += async (_, _) =>
            await AddBookmarkAtAsync(_viewModel.ChapterIndex, _offsets[blockIndex]);
        var copyItem = new MenuFlyoutItem { Text = "复制本段" };
        copyItem.Click += (_, _) => CopyToClipboard(blockIndex);
        flyout.Items.Add(speakItem);
        flyout.Items.Add(bookmarkItem);
        flyout.Items.Add(copyItem);
        block.ContextFlyout = flyout;
    }

    private void CopyToClipboard(int blockIndex)
    {
        if (blockIndex < 0 || blockIndex >= _blocks.Count)
        {
            return;
        }
        try
        {
            var package = new Windows.ApplicationModel.DataTransfer.DataPackage();
            package.SetText(_blocks[blockIndex].Text);
            Windows.ApplicationModel.DataTransfer.Clipboard.SetContent(package);
            TtsStatusText.Text = "已复制本段到剪贴板";
        }
        catch
        {
            TtsStatusText.Text = "复制失败";
        }
    }

    /// <summary>从指定段落开始朗读（右键菜单）。</summary>
    private async Task SpeakFromBlockAsync(int blockIndex)
    {
        if (blockIndex < 0 || blockIndex >= _blocks.Count)
        {
            return;
        }
        var text = string.Join("\n\n", _blocks.Skip(blockIndex).Select(b => b.Text));
        _pageEndBlock = _blocks.Count - 1;
        TtsStatusText.Text = "从这里开始朗读…";
        await SpeakAsync(text, TtsMode.Page, _offsets[blockIndex]);
    }

    // ---------------- 排版设置 / 主题 ----------------

    private SolidColorBrush _textBrush = new(Color.FromArgb(255, 235, 235, 235));
    private bool _highContrast;

    private async Task LoadReaderSettingsAsync()
    {
        try
        {
            _readerSettings = await Task.Run(ReaderNative.GetReaderSettings);
        }
        catch
        {
            _readerSettings = new ReaderSettingsDto();
        }
        _highContrast = DetectHighContrast();
        ApplyReaderSettings();
        WordTrackCheck.IsChecked = _readerSettings.WordTracking;
        FollowCheck.IsChecked = _readerSettings.FollowTts;
    }

    private static bool DetectHighContrast()
    {
        try
        {
            var settings = new Windows.UI.ViewManagement.AccessibilitySettings();
            return settings.HighContrast;
        }
        catch
        {
            return false;
        }
    }

    private void ApplyReaderSettings()
    {
        ApplyTheme();
        ParagraphPanel.Padding = new Thickness(
            _readerSettings.Margin, 28, _readerSettings.Margin, 100);
        ParagraphPanel.MaxWidth = 860 + Math.Max(0, _readerSettings.Margin - 36) * 2;
        foreach (var block in _blocks)
        {
            ApplyBlockStyle(block);
        }
    }

    private void ApplyTheme()
    {
        var theme = _highContrast ? "system" : _readerSettings.Theme;
        switch (theme)
        {
            case "light":
                RootGrid.Background = new SolidColorBrush(Color.FromArgb(255, 250, 250, 250));
                _textBrush = new SolidColorBrush(Color.FromArgb(255, 28, 28, 30));
                break;
            case "sepia":
                RootGrid.Background = new SolidColorBrush(Color.FromArgb(255, 246, 238, 219));
                _textBrush = new SolidColorBrush(Color.FromArgb(255, 66, 53, 32));
                break;
            case "system":
                RootGrid.Background = (Brush)Application.Current.Resources["ApplicationPageBackgroundThemeBrush"];
                _textBrush = (SolidColorBrush)Application.Current.Resources["TextFillColorPrimaryBrush"];
                break;
            default:
                RootGrid.Background = new SolidColorBrush(Color.FromArgb(255, 24, 24, 26));
                _textBrush = new SolidColorBrush(Color.FromArgb(255, 233, 233, 235));
                break;
        }
    }

    private async void Typography_Click(object sender, RoutedEventArgs e)
    {
        var fonts = new[] { "Microsoft YaHei UI", "SimSun", "SimHei", "KaiTi", "Segoe UI" };
        var fontCombo = new ComboBox
        {
            HorizontalAlignment = HorizontalAlignment.Stretch,
            ItemsSource = fonts,
            SelectedItem = fonts.Contains(_readerSettings.FontFamily)
                ? _readerSettings.FontFamily
                : fonts[0],
        };
        var sizeSlider = new Slider
        {
            Minimum = 14,
            Maximum = 32,
            StepFrequency = 1,
            Value = _readerSettings.FontSize,
        };
        var lineSlider = new Slider
        {
            Minimum = 1.3,
            Maximum = 2.4,
            StepFrequency = 0.1,
            Value = _readerSettings.LineHeight / _readerSettings.FontSize,
        };
        var marginSlider = new Slider
        {
            Minimum = 0,
            Maximum = 160,
            StepFrequency = 8,
            Value = _readerSettings.Margin,
        };
        var themes = new[] { "深色", "浅色", "护眼" };
        var themeCombo = new ComboBox
        {
            HorizontalAlignment = HorizontalAlignment.Stretch,
            ItemsSource = themes,
            SelectedIndex = _readerSettings.Theme switch
            {
                "light" => 1,
                "sepia" => 2,
                _ => 0,
            },
        };
        var sizeText = new TextBlock { Text = $"{_readerSettings.FontSize:0} px", Opacity = 0.7 };
        var lineText = new TextBlock
        {
            Text = $"{(lineSlider.Value):0.0} 倍",
            Opacity = 0.7,
        };
        var marginText = new TextBlock { Text = $"{_readerSettings.Margin:0} px", Opacity = 0.7 };

        var panel = new StackPanel { Spacing = 10, Width = 460 };
        panel.Children.Add(new TextBlock { Text = "字体" });
        panel.Children.Add(fontCombo);
        panel.Children.Add(new TextBlock { Text = "字号" });
        panel.Children.Add(sizeSlider);
        panel.Children.Add(sizeText);
        panel.Children.Add(new TextBlock { Text = "行距" });
        panel.Children.Add(lineSlider);
        panel.Children.Add(lineText);
        panel.Children.Add(new TextBlock { Text = "页边距" });
        panel.Children.Add(marginSlider);
        panel.Children.Add(marginText);
        panel.Children.Add(new TextBlock { Text = "主题" });
        panel.Children.Add(themeCombo);
        if (_highContrast)
        {
            panel.Children.Add(new TextBlock
            {
                Text = "系统已开启高对比度，主题颜色暂由系统控制。",
                Opacity = 0.7,
                TextWrapping = TextWrapping.Wrap,
            });
        }

        var apply = new Action(() =>
        {
            var chosenFont = fontCombo.SelectedItem as string ?? _readerSettings.FontFamily;
            _readerSettings.FontFamily = chosenFont;
            _readerSettings.FontSize = Math.Round(sizeSlider.Value);
            _readerSettings.LineHeight = Math.Round(sizeSlider.Value * lineSlider.Value, 1);
            _readerSettings.Margin = Math.Round(marginSlider.Value);
            _readerSettings.Theme = themeCombo.SelectedIndex switch
            {
                1 => "light",
                2 => "sepia",
                _ => "dark",
            };
            sizeText.Text = $"{_readerSettings.FontSize:0} px";
            lineText.Text = $"{lineSlider.Value:0.0} 倍";
            marginText.Text = $"{_readerSettings.Margin:0} px";
            ApplyReaderSettings();
        });
        fontCombo.SelectionChanged += (_, _) => apply();
        sizeSlider.ValueChanged += (_, _) => apply();
        lineSlider.ValueChanged += (_, _) => apply();
        marginSlider.ValueChanged += (_, _) => apply();
        themeCombo.SelectionChanged += (_, _) => apply();

        var dialog = new ContentDialog
        {
            XamlRoot = XamlRoot,
            Title = "排版设置",
            Content = new ScrollViewer { Content = panel, MaxHeight = 520 },
            PrimaryButtonText = "保存",
            CloseButtonText = "取消",
            DefaultButton = ContentDialogButton.Primary,
        };
        AutomationProperties.SetName(fontCombo, "字体");
        AutomationProperties.SetName(sizeSlider, "字号");
        AutomationProperties.SetName(lineSlider, "行距");
        AutomationProperties.SetName(marginSlider, "页边距");
        AutomationProperties.SetName(themeCombo, "主题");
        var result = await dialog.ShowAsync();
        if (result != ContentDialogResult.Primary)
        {
            await LoadReaderSettingsAsync();
            return;
        }
        try
        {
            _readerSettings = await Task.Run(() => ReaderNative.SetReaderSettings(_readerSettings));
            ApplyReaderSettings();
            TtsStatusText.Text = "排版设置已保存";
        }
        catch (Exception ex)
        {
            await Dialogs.ShowErrorAsync(XamlRoot, "保存排版设置失败", ex.Message);
        }
    }

    // ---------------- 目录（含章节内锚点） ----------------

    private List<TocItemDto> _toc = new();

    private async Task LoadTocAsync()
    {
        try
        {
            _toc = await Task.Run(() => ReaderNative.GetToc(_viewModel.BookId));
        }
        catch
        {
            _toc = new List<TocItemDto>();
        }
        if (_toc.Count == 0)
        {
            _toc = _viewModel.Chapters.Select(chapter => new TocItemDto
            {
                Label = chapter.Title,
                DisplayLabel = chapter.Title,
                ChapterIndex = chapter.Index,
                CharOffset = 0,
                IsAnchor = false,
            }).ToList();
        }
        TocList.ItemsSource = _toc;
    }

    private void UpdateChapterButtons()
    {
        PrevButton.IsEnabled = _viewModel.ChapterIndex > 0;
        NextButton.IsEnabled = _viewModel.ChapterIndex < _viewModel.Chapters.Count - 1;
    }

    private void RestoreOffset(int charOffset)
    {
        if (_blocks.Count == 0)
        {
            return;
        }

        var target = Math.Max(0, charOffset);
        var index = 0;
        for (var i = 0; i < _offsets.Count; i++)
        {
            if (_offsets[i] <= target)
            {
                index = i;
            }
            else
            {
                break;
            }
        }
        _blocks[index].StartBringIntoView(new BringIntoViewOptions
        {
            AnimationDesired = false,
            VerticalAlignmentRatio = 0.1,
        });
    }

    /// <summary>把当前视口第一个段落的起始字符偏移作为阅读进度。</summary>
    private int ComputeViewportOffset()
    {
        if (_blocks.Count == 0)
        {
            return 0;
        }

        var top = ReaderScroll.VerticalOffset;
        for (var i = 0; i < _blocks.Count; i++)
        {
            if (!TryGetBlockTop(_blocks[i], out var blockTop))
            {
                continue;
            }
            if (blockTop + _blocks[i].ActualHeight > top + 1)
            {
                return _offsets[i];
            }
        }
        return _totalChars;
    }

    private bool TryGetBlockTop(TextBlock block, out double top)
    {
        top = 0;
        try
        {
            top = block.TransformToVisual(ParagraphPanel).TransformPoint(new Point(0, 0)).Y;
            return true;
        }
        catch
        {
            return false;
        }
    }

    private async Task SaveProgressAsync()
    {
        if (string.IsNullOrEmpty(_viewModel.BookId))
        {
            return;
        }
        try
        {
            // 跟读模式：朗读中把进度保存在当前朗读句，而不是视口位置。
            var offset = _readerSettings.FollowTts
                         && _ttsMode != TtsMode.None
                         && _lastSpokenChapter == _viewModel.ChapterIndex
                ? _lastSpokenOffset
                : ComputeViewportOffset();
            await _viewModel.SaveProgressAsync(offset);
        }
        catch
        {
            // 防抖保存失败可忽略，下次滚动或切换章节时会重试。
        }
    }

    private void ReaderScroll_ViewChanged(object sender, ScrollViewerViewChangedEventArgs e)
    {
        if (!e.IsIntermediate)
        {
            _saveTimer.Start();
        }
    }

    private void Back_Click(object sender, RoutedEventArgs e)
    {
        CancelPrefetch();
        _ttsMode = TtsMode.None;
        SaveImmediately();
        _tts.Stop();
        if (Frame.CanGoBack)
        {
            Frame.GoBack();
        }
        else
        {
            Frame.Navigate(typeof(LibraryPage));
        }
    }

    private async void PrevChapter_Click(object sender, RoutedEventArgs e)
    {
        if (_viewModel.ChapterIndex <= 0)
        {
            return;
        }
        CancelPrefetch();
        _ttsMode = TtsMode.None;
        SaveImmediately();
        _tts.Stop();
        await LoadChapterAsync(_viewModel.ChapterIndex - 1);
        await Task.Delay(80);
        RestoreOffset(0);
    }

    private async void NextChapter_Click(object sender, RoutedEventArgs e)
    {
        if (_viewModel.ChapterIndex >= _viewModel.Chapters.Count - 1)
        {
            return;
        }
        CancelPrefetch();
        _ttsMode = TtsMode.None;
        SaveImmediately();
        _tts.Stop();
        await LoadChapterAsync(_viewModel.ChapterIndex + 1);
        await Task.Delay(80);
        RestoreOffset(0);
    }

    private async void Search_Click(object sender, RoutedEventArgs e)
    {
        var bookId = _viewModel.BookId;
        if (string.IsNullOrEmpty(bookId))
        {
            return;
        }
        var input = new TextBox
        {
            PlaceholderText = "输入关键词，搜索全书正文",
            HorizontalAlignment = HorizontalAlignment.Stretch,
        };
        var status = new TextBlock
        {
            Text = "输入关键词后自动搜索；点击结果跳转并高亮；Enter 跳到第一条。",
            Opacity = 0.72,
            TextWrapping = TextWrapping.Wrap,
        };
        var hint = new TextBlock
        {
            Text = "跳转后可用 F3 / Shift+F3 在命中之间移动，Esc 清除高亮。",
            Opacity = 0.6,
            FontSize = 12,
            TextWrapping = TextWrapping.Wrap,
        };
        var results = new StackPanel { Spacing = 4 };
        var scroll = new ScrollViewer
        {
            Content = results,
            Height = 360,
            VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
        };
        var content = new StackPanel { Spacing = 10, Width = 540 };
        content.Children.Add(input);
        content.Children.Add(status);
        content.Children.Add(hint);
        content.Children.Add(scroll);

        var dialog = new ContentDialog
        {
            XamlRoot = XamlRoot,
            Title = "书内搜索",
            Content = content,
            CloseButtonText = "关闭",
            DefaultButton = ContentDialogButton.Close,
        };
        var cts = new CancellationTokenSource();
        CancellationTokenSource? queryCts = null;
        SearchResultDto? selected = null;
        var found = new List<SearchResultDto>();

        async Task RunSearchAsync()
        {
            queryCts?.Cancel();
            queryCts?.Dispose();
            queryCts = CancellationTokenSource.CreateLinkedTokenSource(cts.Token);
            var token = queryCts.Token;
            var query = input.Text.Trim();
            results.Children.Clear();
            if (query.Length == 0)
            {
                status.Text = "输入关键词后自动搜索；点击结果跳转并高亮。";
                return;
            }
            if (query.Length > 50)
            {
                status.Text = "关键词太长，请缩短后再试。";
                return;
            }
            try
            {
                await Task.Delay(250, token);
                status.Text = "搜索中…";
                var foundItems = await Task.Run(
                    () => ReaderNative.SearchBook(bookId, query, 50),
                    token);
                token.ThrowIfCancellationRequested();
                found.Clear();
                found.AddRange(foundItems);
                status.Text = found.Count == 0
                    ? "没有找到匹配内容。"
                    : $"找到 {found.Count} 条结果（最多显示 50 条）。";
                foreach (var result in found)
                {
                    var title = new TextBlock
                    {
                        Text = $"第 {result.ChapterIndex + 1} 章 · {result.ChapterTitle}",
                        FontWeight = Microsoft.UI.Text.FontWeights.SemiBold,
                        FontSize = 13,
                    };
                    var snippet = new TextBlock
                    {
                        Text = result.Snippet,
                        TextWrapping = TextWrapping.Wrap,
                        Opacity = 0.8,
                        FontSize = 13,
                        Margin = new Thickness(0, 3, 0, 0),
                    };
                    var itemPanel = new StackPanel { Spacing = 0 };
                    itemPanel.Children.Add(title);
                    itemPanel.Children.Add(snippet);
                    var button = new Button
                    {
                        Content = itemPanel,
                        Tag = result,
                        HorizontalAlignment = HorizontalAlignment.Stretch,
                        HorizontalContentAlignment = HorizontalAlignment.Left,
                        Padding = new Thickness(10, 8, 10, 8),
                        Background = new SolidColorBrush(Color.FromArgb(0, 0, 0, 0)),
                    };
                    AutomationProperties.SetName(
                        button,
                        $"第 {result.ChapterIndex + 1} 章 · {result.ChapterTitle} · {result.Snippet}");
                    button.Click += (_, _) =>
                    {
                        selected = result;
                        dialog.Hide();
                    };
                    results.Children.Add(button);
                }
            }
            catch (OperationCanceledException)
            {
                // 对话框关闭或输入变化，忽略。
            }
            catch (NativeException ex)
            {
                status.Text = $"搜索失败：{ex.Message}";
            }
            catch (Exception ex)
            {
                status.Text = $"搜索失败：{ex.Message}";
            }
        }

        input.TextChanged += (_, _) => _ = RunSearchAsync();
        input.Loaded += (_, _) => input.Focus(FocusState.Programmatic);
        input.KeyDown += (_, args) =>
        {
            if (args.Key == Windows.System.VirtualKey.Enter && found.Count > 0)
            {
                args.Handled = true;
                selected = found[0];
                dialog.Hide();
            }
            else if (args.Key == Windows.System.VirtualKey.Escape)
            {
                args.Handled = true;
                dialog.Hide();
            }
        };
        await dialog.ShowAsync();
        cts.Cancel();
        queryCts?.Cancel();
        cts.Dispose();
        _searchResults = found;
        if (selected is not null)
        {
            _searchResultIndex = Math.Max(0, found.IndexOf(selected));
            await JumpToSearchResultAsync(selected);
        }
    }

    /// <summary>F3 / Shift+F3：在当前搜索结果之间前后移动。</summary>
    private async Task MoveSearchResultAsync(int delta)
    {
        if (_searchResults.Count == 0)
        {
            TtsStatusText.Text = "当前没有搜索结果（先按 Ctrl+F 搜索）";
            return;
        }
        _searchResultIndex = (_searchResultIndex + delta + _searchResults.Count) % _searchResults.Count;
        var result = _searchResults[_searchResultIndex];
        await JumpToSearchResultAsync(result);
        TtsStatusText.Text = $"命中 {_searchResultIndex + 1}/{_searchResults.Count}（F3 下一个，Shift+F3 上一个）";
    }

    private async Task JumpToSearchResultAsync(SearchResultDto result)
    {
        if (result.ChapterIndex != _viewModel.ChapterIndex)
        {
            SaveImmediately();
            await LoadChapterAsync(result.ChapterIndex);
            await Task.Delay(100);
        }
        RestoreOffset(result.CharOffset);
        if (result.MatchInTitle)
        {
            TtsStatusText.Text = $"已跳到第 {result.ChapterIndex + 1} 章（标题命中）";
            ClearSearchHighlight();
        }
        else
        {
            ApplySearchHighlight(result.CharOffset, result.MatchLength);
            TtsStatusText.Text = "已定位到搜索结果（蓝色高亮）";
        }
    }

    // ---------------- 书签 ----------------

    private async Task LoadBookmarksAsync()
    {
        try
        {
            var items = await Task.Run(() => ReaderNative.ListBookmarks(_viewModel.BookId));
            _bookmarks.Clear();
            _bookmarks.AddRange(items);
        }
        catch
        {
            _bookmarks.Clear();
        }
    }

    private async Task<BookmarkDto?> AddBookmarkAtAsync(int chapterIndex, int charOffset, string? note = null)
    {
        try
        {
            var bookmark = await Task.Run(() => ReaderNative.AddBookmark(new BookmarkInputDto
            {
                BookId = _viewModel.BookId,
                ChapterIndex = chapterIndex,
                CharOffset = Math.Max(0, charOffset),
                Note = note,
            }));
            await LoadBookmarksAsync();
            TtsStatusText.Text = $"已添加书签（共 {_bookmarks.Count} 条）";
            return bookmark;
        }
        catch (Exception ex)
        {
            TtsStatusText.Text = $"添加书签失败：{ex.Message}";
            return null;
        }
    }

    private async void Bookmarks_Click(object sender, RoutedEventArgs e)
    {
        await LoadBookmarksAsync();
        var list = new StackPanel { Spacing = 4 };
        var scroll = new ScrollViewer
        {
            Content = list,
            Height = 360,
            VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
        };
        var status = new TextBlock
        {
            Text = _bookmarks.Count == 0 ? "还没有书签，点“添加当前位置”或右键段落添加。" : $"共 {_bookmarks.Count} 条书签。",
            Opacity = 0.75,
            TextWrapping = TextWrapping.Wrap,
        };
        var content = new StackPanel { Spacing = 10, Width = 520 };
        content.Children.Add(status);
        content.Children.Add(scroll);

        var dialog = new ContentDialog
        {
            XamlRoot = XamlRoot,
            Title = "书签",
            Content = content,
            PrimaryButtonText = "添加当前位置",
            CloseButtonText = "关闭",
            DefaultButton = ContentDialogButton.Close,
        };
        BookmarkDto? jumpTo = null;

        void Rebuild()
        {
            list.Children.Clear();
            foreach (var bookmark in _bookmarks)
            {
                var title = new TextBlock
                {
                    Text = $"第 {bookmark.ChapterIndex + 1} 章 · {bookmark.ChapterTitle}",
                    FontWeight = Microsoft.UI.Text.FontWeights.SemiBold,
                    FontSize = 13,
                };
                var detail = new TextBlock
                {
                    Text = string.IsNullOrWhiteSpace(bookmark.Note)
                        ? $"{bookmark.CreatedAt} · 位置 {bookmark.CharOffset}"
                        : $"{bookmark.CreatedAt} · {bookmark.Note}",
                    Opacity = 0.75,
                    FontSize = 12,
                    TextWrapping = TextWrapping.Wrap,
                    Margin = new Thickness(0, 2, 0, 0),
                };
                var textPanel = new StackPanel();
                textPanel.Children.Add(title);
                textPanel.Children.Add(detail);
                var jumpButton = new Button
                {
                    Content = textPanel,
                    HorizontalAlignment = HorizontalAlignment.Stretch,
                    HorizontalContentAlignment = HorizontalAlignment.Left,
                    Padding = new Thickness(10, 8, 10, 8),
                    Background = new SolidColorBrush(Color.FromArgb(0, 0, 0, 0)),
                };
                AutomationProperties.SetName(jumpButton,
                    $"书签：第 {bookmark.ChapterIndex + 1} 章 {bookmark.ChapterTitle}");
                jumpButton.Click += (_, _) =>
                {
                    jumpTo = bookmark;
                    dialog.Hide();
                };
                var row = new Grid();
                row.ColumnDefinitions.Add(new ColumnDefinition());
                row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
                row.Children.Add(jumpButton);
                var deleteButton = new Button
                {
                    Content = "删除",
                    Padding = new Thickness(10, 6, 10, 6),
                    Margin = new Thickness(4, 0, 0, 0),
                    VerticalAlignment = VerticalAlignment.Center,
                };
                AutomationProperties.SetName(deleteButton, $"删除书签 {bookmark.Id}");
                var captured = bookmark;
                deleteButton.Click += async (_, _) =>
                {
                    try
                    {
                        await Task.Run(() => ReaderNative.DeleteBookmark(captured.Id));
                        await LoadBookmarksAsync();
                        status.Text = _bookmarks.Count == 0
                            ? "还没有书签，点“添加当前位置”或右键段落添加。"
                            : $"共 {_bookmarks.Count} 条书签。";
                        Rebuild();
                    }
                    catch (Exception ex)
                    {
                        status.Text = $"删除失败：{ex.Message}";
                    }
                };
                Grid.SetColumn(deleteButton, 1);
                row.Children.Add(deleteButton);
                list.Children.Add(row);
            }
            if (_bookmarks.Count == 0)
            {
                list.Children.Add(new TextBlock { Text = "（空）", Opacity = 0.6 });
            }
        }

        Rebuild();
        var result = await dialog.ShowAsync();
        if (result == ContentDialogResult.Primary)
        {
            await AddBookmarkAtAsync(_viewModel.ChapterIndex, ComputeViewportOffset());
        }
        if (jumpTo is not null)
        {
            if (jumpTo.ChapterIndex != _viewModel.ChapterIndex)
            {
                SaveImmediately();
                await LoadChapterAsync(jumpTo.ChapterIndex);
                await Task.Delay(100);
            }
            RestoreOffset(jumpTo.CharOffset);
            TtsStatusText.Text = "已跳到书签位置";
        }
    }

    private void Toc_Click(object sender, RoutedEventArgs e)
    {
        TocSplit.IsPaneOpen = !TocSplit.IsPaneOpen;
    }

    private void TocClose_Click(object sender, RoutedEventArgs e)
    {
        TocSplit.IsPaneOpen = false;
    }

    private async void TocList_ItemClick(object sender, ItemClickEventArgs e)
    {
        if (e.ClickedItem is not TocItemDto item)
        {
            return;
        }
        CancelPrefetch();
        _ttsMode = TtsMode.None;
        SaveImmediately();
        _tts.Stop();
        if (item.ChapterIndex != _viewModel.ChapterIndex)
        {
            await LoadChapterAsync(item.ChapterIndex);
            await Task.Delay(80);
        }
        RestoreOffset(Math.Max(0, item.CharOffset));
        TocSplit.IsPaneOpen = false;
    }

    private void ContinuousCheck_Changed(object sender, RoutedEventArgs e)
    {
        if (ContinuousCheck.IsChecked != true)
        {
            CancelPrefetch();
        }
    }

    private void TrackTextCheck_Changed(object sender, RoutedEventArgs e)
    {
        if (TrackTextCheck.IsChecked != true)
        {
            ClearTrackingHighlight();
        }
    }

    private async void WordTrackCheck_Changed(object sender, RoutedEventArgs e)
    {
        _readerSettings.WordTracking = WordTrackCheck.IsChecked == true;
        await PersistReaderSettingsAsync();
    }

    private async void FollowCheck_Changed(object sender, RoutedEventArgs e)
    {
        _readerSettings.FollowTts = FollowCheck.IsChecked == true;
        await PersistReaderSettingsAsync();
        TtsStatusText.Text = _readerSettings.FollowTts
            ? "跟读已开启：朗读时同步保存阅读进度"
            : "跟读已关闭：朗读不影响阅读进度";
    }

    private async Task PersistReaderSettingsAsync()
    {
        try
        {
            _readerSettings = await Task.Run(() => ReaderNative.SetReaderSettings(_readerSettings));
        }
        catch
        {
            // 设置保存失败不打断阅读，下一次修改会重试。
        }
    }

    private void OnTtsPlaybackStarted(object? sender, EventArgs e)
    {
        // 音频真正开始播放后才允许“暂停”，否则合成阶段点“暂停”会让人以为可暂停。
        PauseButton.IsEnabled = true;
        // 第一句刚开始播放，立刻在后台预合成下一章；不必等整章合成结束。
        if (_multiVoice
            || ContinuousCheck.IsChecked != true
            || VoiceCombo.SelectedItem is not VoiceDto voice)
        {
            return;
        }
        StartPrefetchNextChapter(voice.Id, SpeedSlider.Value);
    }

    private void OnTtsTextPositionChanged(object? sender, TtsTextPositionEventArgs e)
    {
        _lastSpokenOffset = _ttsBaseOffset + e.Start;
        _lastSpokenChapter = _viewModel.ChapterIndex;
        if (_readerSettings.FollowTts && _ttsMode != TtsMode.None)
        {
            // 跟读：朗读进度即阅读进度（复用防抖保存）。
            _saveTimer.Start();
        }
        var generation = _trackingGeneration;
        var start = _ttsBaseOffset + e.Start;
        var length = e.Length;
        var duration = e.DurationSeconds;
        if (_readerSettings.FollowTts
            && _ttsMode != TtsMode.None
            && (DateTime.UtcNow - _lastFollowSave).TotalSeconds >= 2)
        {
            _lastFollowSave = DateTime.UtcNow;
            var followOffset = _lastSpokenOffset;
            _ = DispatcherQueue.TryEnqueue(async () =>
            {
                try
                {
                    await _viewModel.SaveProgressAsync(followOffset);
                }
                catch
                {
                    // 跟读保存失败不打断朗读。
                }
            });
        }
        DispatcherQueue.TryEnqueue(() =>
        {
            if (generation != _trackingGeneration
                || _ttsMode == TtsMode.None
                || TrackTextCheck.IsChecked != true)
            {
                return;
            }
            _wordSegmentStart = start;
            _wordSegmentLength = length;
            _wordSegmentDuration = duration;
            _wordProgress = e.Progress;
            var highlightLength = length;
            var brush = _trackingBrush;
            if (_readerSettings.WordTracking)
            {
                // 逐字：只高亮到当前进度，进度由 TtsService 按播放位置换算（不依赖本地计时器）。
                highlightLength = Math.Clamp((int)Math.Round(length * e.Progress), 1, length);
                brush = _wordBrush;
            }
            // 关闭逐字时同一句会被反复通知，避免重复刷新高亮。
            if (!_readerSettings.WordTracking
                && start == _lastHighlightStart
                && highlightLength == _lastHighlightLength)
            {
                return;
            }
            _lastHighlightStart = start;
            _lastHighlightLength = highlightLength;
            ApplyTrackingHighlight(start, highlightLength, brush);
        });
    }

    /// <summary>把“当前正在播放的句子”在正文中高亮；句子跨段落时逐段标出。</summary>
    private void ApplyTrackingHighlight(int chapterStart, int chapterLength, SolidColorBrush? brush = null)
    {
        ClearHighlighterRanges();
        if (chapterLength <= 0 || _blocks.Count == 0)
        {
            return;
        }

        var firstBlock = -1;
        for (var i = 0; i < _blocks.Count; i++)
        {
            var blockStart = _offsets[i];
            var blockEnd = blockStart + _blocks[i].Text.Length;
            var start = Math.Max(chapterStart, blockStart);
            var end = Math.Min(chapterStart + chapterLength, blockEnd);
            if (end <= start)
            {
                continue;
            }

            var highlighter = new TextHighlighter
            {
                Background = brush ?? _trackingBrush,
            };
            highlighter.Ranges.Add(new TextRange
            {
                StartIndex = start - blockStart,
                Length = end - start,
            });
            _blocks[i].TextHighlighters.Add(highlighter);
            if (firstBlock < 0)
            {
                firstBlock = i;
            }
        }

        if (firstBlock >= 0)
        {
            EnsureOffsetVisible(chapterStart);
        }
    }

    private void ClearTrackingHighlight()
    {
        _trackingGeneration++;
        _wordSegmentDuration = 0;
        _wordProgress = 0;
        _lastHighlightStart = -1;
        _lastHighlightLength = -1;
        ClearHighlighterRanges();
    }

    private void ClearSearchHighlight()
    {
        foreach (var (block, highlighter) in _searchHighlights)
        {
            block.TextHighlighters.Remove(highlighter);
        }
        _searchHighlights.Clear();
    }

    private void ApplySearchHighlight(int chapterStart, int chapterLength)
    {
        ClearSearchHighlight();
        if (chapterLength <= 0 || _blocks.Count == 0)
        {
            return;
        }
        var firstBlock = -1;
        for (var i = 0; i < _blocks.Count; i++)
        {
            var blockStart = _offsets[i];
            var blockEnd = blockStart + _blocks[i].Text.Length;
            var start = Math.Max(chapterStart, blockStart);
            var end = Math.Min(chapterStart + chapterLength, blockEnd);
            if (end <= start)
            {
                continue;
            }
            var highlighter = new TextHighlighter { Background = _searchBrush };
            highlighter.Ranges.Add(new TextRange
            {
                StartIndex = start - blockStart,
                Length = end - start,
            });
            _blocks[i].TextHighlighters.Add(highlighter);
            _searchHighlights.Add((_blocks[i], highlighter));
            if (firstBlock < 0)
            {
                firstBlock = i;
            }
        }
        if (firstBlock >= 0)
        {
            EnsureTrackingVisible(firstBlock);
        }
    }

    private void ClearHighlighterRanges()
    {
        foreach (var block in _blocks)
        {
            block.TextHighlighters.Clear();
        }
    }

    private void EnsureTrackingVisible(int blockIndex)
    {
        if (blockIndex < 0 || blockIndex >= _blocks.Count || !TryGetBlockTop(_blocks[blockIndex], out var blockTop))
        {
            return;
        }
        var top = ReaderScroll.VerticalOffset;
        var bottom = top + ReaderScroll.ViewportHeight;
        var blockBottom = blockTop + _blocks[blockIndex].ActualHeight;
        if (blockTop < top + 4 || blockBottom > bottom - 4)
        {
            _blocks[blockIndex].StartBringIntoView(new BringIntoViewOptions
            {
                AnimationDesired = false,
                VerticalAlignmentRatio = 0.3,
            });
        }
    }

    /// <summary>
    /// 让「某个字符位置」进入视口，而不是按整段滚动。
    ///
    /// 中文长文常把整段渲染成一个 TextBlock，段落可能比一屏还高；
    /// 只用 StartBringIntoView(段落) 时，高亮在段落中后部就仍可能在屏幕外，
    /// 表现为“高亮走了但页面不动”。这里按字符在段落中的比例估算纵坐标，
    /// 再用 ChangeView 直接滚到合适位置（高亮保持在视口 35% 附近）。
    /// </summary>
    private void EnsureOffsetVisible(int chapterOffset)
    {
        if (_blocks.Count == 0)
        {
            return;
        }
        var target = Math.Max(0, chapterOffset);
        var index = 0;
        for (var i = 0; i < _offsets.Count; i++)
        {
            if (_offsets[i] <= target)
            {
                index = i;
            }
            else
            {
                break;
            }
        }
        var block = _blocks[index];
        if (!TryGetBlockTop(block, out var blockTop))
        {
            return;
        }
        var textLength = Math.Max(1, block.Text.Length);
        var local = Math.Clamp(target - _offsets[index], 0, textLength);
        var blockHeight = Math.Max(1, block.ActualHeight);
        // 按字符比例估算高亮所在行的纵坐标（中文等宽，线性近似足够）。
        var y = blockTop + blockHeight * local / textLength;

        var viewTop = ReaderScroll.VerticalOffset;
        var viewHeight = Math.Max(1, ReaderScroll.ViewportHeight);
        var safeTop = viewTop + viewHeight * 0.12;
        var safeBottom = viewTop + viewHeight * 0.88;
        if (y >= safeTop && y <= safeBottom)
        {
            return;
        }
        var desired = Math.Max(0, y - viewHeight * 0.35);
        ReaderScroll.ChangeView(null, desired, null, false);
        TrackScrollDebug($"offset={chapterOffset} block={index} y={y:0} viewTop={viewTop:0} height={viewHeight:0} -> desired={desired:0}");
    }

    private static readonly bool ScrollDebugEnabled =
        Environment.GetEnvironmentVariable("READER_DEBUG_SCROLL") == "1";

    private static void TrackScrollDebug(string message)
    {
        if (!ScrollDebugEnabled)
        {
            return;
        }
        try
        {
            var path = System.IO.Path.Combine(System.IO.Path.GetTempPath(), "reader-scroll.log");
            System.IO.File.AppendAllText(path, $"{DateTime.Now:HH:mm:ss.fff} {message}{Environment.NewLine}");
        }
        catch
        {
            // 调试日志失败不影响阅读。
        }
    }

    // ---------------- 朗读 ----------------

    private async Task LoadVoicesAsync()
    {
        try
        {
            var config = await Task.Run(ReaderNative.GetTtsConfig);
            _voices = await Task.Run(ReaderNative.ListVoices);
            ApplyTtsConfig(config);
        }
        catch (NativeException ex)
        {
            _ttsReady = false;
            SetTtsBusy(false);
            TtsStatusText.Text = ex.Message;
        }
    }

    private void ApplyTtsConfig(TtsConfigDto config)
    {
        VoiceCombo.ItemsSource = _voices;
        VoiceCombo.IsEnabled = _voices.Count > 0;
        if (_voices.Count > 0)
        {
            var preferred = _voices.FirstOrDefault(v => v.Id == config.DefaultVoiceId) ?? _voices[0];
            VoiceCombo.SelectedItem = preferred;
        }

        _ttsReady = config.Configured && _voices.Count > 0;
        _multiVoice = config.MultiVoice && config.Provider == "mimo" && _ttsReady;
        _tts.MaxParallelSynthesis = config.Provider == "mimo" ? 3 : 1;
        _tts.InitialBufferSeconds = config.Provider == "mimo" ? 20.0 : 8.0;
        _tts.PreSynthesizeAll = config.FullPreSynthesize;
        if (!_ttsReady)
        {
            TtsStatusText.Text = config.Error ?? "朗读暂不可用";
        }
        else
        {
            var providerText = config.Provider == "mimo" ? "小米 MiMo" : "Piper";
            TtsStatusText.Text = _multiVoice
                ? $"朗读就绪 · {providerText} · {_voices.Count} 个音色 · 多音色"
                : $"朗读就绪 · {providerText} · {_voices.Count} 个音色";
        }
        SetTtsBusy(false);
    }

    private async void TtsSettings_Click(object sender, RoutedEventArgs e)
    {
        TtsConfigDto config;
        try
        {
            config = await Task.Run(ReaderNative.GetTtsConfig);
            _voices = await Task.Run(ReaderNative.ListVoices);
        }
        catch (NativeException ex)
        {
            await Dialogs.ShowErrorAsync(XamlRoot, "读取朗读配置失败", ex.Message);
            return;
        }

        var providerBox = new ComboBox { HorizontalAlignment = HorizontalAlignment.Stretch };
        var mimoItem = new ComboBoxItem { Content = "小米 MiMo（在线，推荐）", Tag = "mimo" };
        var piperItem = new ComboBoxItem { Content = "Piper（离线备用）", Tag = "piper" };
        providerBox.Items.Add(mimoItem);
        providerBox.Items.Add(piperItem);
        providerBox.SelectedItem = config.Provider == "piper" ? piperItem : mimoItem;

        var keyBox = new PasswordBox
        {
            HorizontalAlignment = HorizontalAlignment.Stretch,
            PlaceholderText = config.MimoApiKeySet ? "已配置；留空保持不变" : "请输入 MiMo API Key",
        };
        var baseUrlBox = new TextBox
        {
            Text = config.MimoBaseUrl,
            HorizontalAlignment = HorizontalAlignment.Stretch,
        };
        var modelBox = new TextBox
        {
            Text = config.MimoModel,
            HorizontalAlignment = HorizontalAlignment.Stretch,
        };
        var voiceBox = new ComboBox { HorizontalAlignment = HorizontalAlignment.Stretch };
        foreach (var voice in _voices)
        {
            voiceBox.Items.Add(voice.DisplayName);
        }
        var defaultIndex = _voices.FindIndex(v => v.Id == config.DefaultVoiceId);
        voiceBox.SelectedIndex = defaultIndex >= 0 ? defaultIndex : (_voices.Count > 0 ? 0 : -1);
        var multiVoiceBox = new CheckBox
        {
            Content = "多音色（AI 分角色：旁白 / 男声 / 女声）",
            IsChecked = config.MultiVoice && config.Provider == "mimo",
            IsEnabled = config.Provider == "mimo",
        };
        var fullPreSynthBox = new CheckBox
        {
            Content = "完整预合成（仅短页/短章；长章会自动边合成边播）",
            IsChecked = config.FullPreSynthesize,
        };

        var panel = new StackPanel { Spacing = 6, MinWidth = 460 };
        void AddLabel(string text) => panel.Children.Add(new TextBlock
        {
            Text = text,
            FontSize = 12,
            Opacity = 0.72,
            Margin = new Thickness(0, 8, 0, 0),
        });

        AddLabel("朗读通道");
        panel.Children.Add(providerBox);
        AddLabel("MiMo API Key（也可用环境变量 MIMO_API_KEY，环境变量优先）");
        panel.Children.Add(keyBox);
        AddLabel("MiMo 接口地址");
        panel.Children.Add(baseUrlBox);
        AddLabel("MiMo 模型");
        panel.Children.Add(modelBox);
        AddLabel("音色（切换通道后请保存并重新打开本窗口刷新列表）");
        panel.Children.Add(voiceBox);
        panel.Children.Add(multiVoiceBox);
        panel.Children.Add(fullPreSynthBox);
        panel.Children.Add(new TextBlock
        {
            Text = "多音色仅对 MiMo 通道生效：用 MiMo 文本模型判断每句是旁白/男声/女声，并自动切换音色（旁白=当前音色，男=白桦，女=冰糖）。会产生额外的文本模型调用费用。",
            TextWrapping = TextWrapping.Wrap,
            Opacity = 0.72,
            FontSize = 12,
            Margin = new Thickness(0, 2, 0, 0),
        });

        AddLabel("第三方角色分析 API（OpenAI 兼容；留空则使用 MiMo 文本模型）");
        var roleUrlBox = new TextBox
        {
            Text = config.RoleApiBaseUrl,
            PlaceholderText = "https://api.example.com/v1",
            HorizontalAlignment = HorizontalAlignment.Stretch,
        };
        var roleKeyBox = new PasswordBox
        {
            HorizontalAlignment = HorizontalAlignment.Stretch,
            PlaceholderText = config.RoleApiKeySet ? "已配置；留空保持不变" : "第三方 API Key",
        };
        var roleModelBox = new TextBox
        {
            Text = config.RoleApiModel,
            PlaceholderText = "例如 gpt-4o-mini / deepseek-chat",
            HorizontalAlignment = HorizontalAlignment.Stretch,
        };
        panel.Children.Add(roleUrlBox);
        panel.Children.Add(roleKeyBox);
        panel.Children.Add(roleModelBox);
        panel.Children.Add(new TextBlock
        {
            Text = "第三方接口需兼容 POST {BaseUrl}/chat/completions，使用 Authorization: Bearer <Key>，返回 choices[0].message.content 为 JSON 角色数组。配置后优先于 MiMo 文本模型。",
            TextWrapping = TextWrapping.Wrap,
            Opacity = 0.72,
            FontSize = 12,
            Margin = new Thickness(0, 2, 0, 0),
        });
        panel.Children.Add(new TextBlock
        {
            Text = "默认音色：冰糖（中文女声）。MiMo 限速 100 请求/分钟；Piper 需要事先运行 scripts\\setup-piper.ps1。",
            TextWrapping = TextWrapping.Wrap,
            Opacity = 0.72,
            FontSize = 12,
            Margin = new Thickness(0, 10, 0, 0),
        });

        var dialog = new ContentDialog
        {
            XamlRoot = XamlRoot,
            Title = "朗读设置",
            Content = new ScrollViewer { Content = panel, MaxHeight = 520 },
            PrimaryButtonText = "保存",
            CloseButtonText = "取消",
            DefaultButton = ContentDialogButton.Primary,
        };
        if (await dialog.ShowAsync() != ContentDialogResult.Primary)
        {
            return;
        }

        var provider = (providerBox.SelectedItem as ComboBoxItem)?.Tag as string ?? "mimo";
        var selectedVoice = voiceBox.SelectedIndex >= 0 && voiceBox.SelectedIndex < _voices.Count
            ? _voices[voiceBox.SelectedIndex].Id
            : null;
        // 只有“当前音色列表就是 MiMo 预置音色”且保存 MiMo 时，才把音色写回 MiMo 配置；
        // 切换通道后需要重新打开设置窗口刷新音色列表。
        var mimoVoice = provider == "mimo" && config.Provider == "mimo" ? selectedVoice : null;
        var input = new TtsConfigInputDto
        {
            Provider = provider,
            MimoApiKey = string.IsNullOrWhiteSpace(keyBox.Password) ? null : keyBox.Password,
            MimoBaseUrl = baseUrlBox.Text,
            MimoModel = modelBox.Text,
            MimoVoice = mimoVoice,
            MultiVoice = provider == "mimo" && multiVoiceBox.IsChecked == true,
            RoleApiBaseUrl = roleUrlBox.Text,
            RoleApiModel = roleModelBox.Text,
            RoleApiKey = string.IsNullOrWhiteSpace(roleKeyBox.Password) ? null : roleKeyBox.Password,
            FullPreSynthesize = fullPreSynthBox.IsChecked == true,
        };

        try
        {
            await Task.Run(() => ReaderNative.SetTtsConfig(input));
            await LoadVoicesAsync();
            await Dialogs.ShowInfoAsync(XamlRoot, "朗读设置已保存", "新的朗读配置已经生效。");
        }
        catch (NativeException ex)
        {
            await Dialogs.ShowErrorAsync(XamlRoot, "保存失败", ex.Message);
        }
        catch (Exception ex)
        {
            await Dialogs.ShowErrorAsync(XamlRoot, "保存失败", ex.Message);
        }
    }

    private (string Text, int BaseOffset, int FirstBlock, int LastBlock) GetVisibleText(int minimumStartBlock = -1)
    {
        if (_blocks.Count == 0)
        {
            return ("", 0, 0, 0);
        }

        var top = ReaderScroll.VerticalOffset;
        var bottom = top + ReaderScroll.ViewportHeight;
        var first = -1;
        var last = -1;
        for (var i = 0; i < _blocks.Count; i++)
        {
            if (!TryGetBlockTop(_blocks[i], out var blockTop))
            {
                continue;
            }
            var blockBottom = blockTop + _blocks[i].ActualHeight;
            if (blockBottom >= top && blockTop <= bottom)
            {
                if (first < 0)
                {
                    first = i;
                }
                last = i;
            }
        }
        if (first < 0)
        {
            first = Math.Max(0, minimumStartBlock);
            last = Math.Min(first + 1, _blocks.Count - 1);
        }
        if (minimumStartBlock >= 0 && first < minimumStartBlock)
        {
            first = minimumStartBlock;
        }
        if (last < first)
        {
            last = Math.Min(first, _blocks.Count - 1);
        }

        var parts = new List<string>();
        for (var i = first; i <= last; i++)
        {
            parts.Add(_blocks[i].Text);
        }
        return (string.Join("\n\n", parts), _offsets[first], first, last);
    }

    private async Task SpeakAsync(string text, TtsMode mode, int baseOffset = 0)
    {
        if (_voices.Count == 0 || VoiceCombo.SelectedItem is not VoiceDto voice)
        {
            TtsStatusText.Text = "没有可用的语音模型";
            return;
        }
        if (string.IsNullOrWhiteSpace(text))
        {
            TtsStatusText.Text = "没有可朗读的文字";
            return;
        }

        CancelPrefetch();
        ClearTrackingHighlight();
        _ttsBaseOffset = baseOffset;
        _ttsMode = mode;
        _lastSpokenOffset = baseOffset;
        _lastSpokenChapter = _viewModel.ChapterIndex;
        _speakCts?.Cancel();
        _speakCts?.Dispose();
        _speakCts = new CancellationTokenSource();
        var speakToken = _speakCts.Token;
        try
        {
            SetTtsBusy(true);
            PauseButton.Content = "暂停";
            IReadOnlyList<string>? segmentVoices = null;
            if (_multiVoice)
            {
                TtsStatusText.Text = "正在分析角色…";
                segmentVoices = await BuildMultiVoiceAsync(text, voice.Id, speakToken);
                speakToken.ThrowIfCancellationRequested();
            }
            TtsStatusText.Text = "正在合成…";
            _synthesizing = true;
            var progress = new Progress<(int Done, int Total)>(
                p =>
                {
                    // 合成结束后可能还有一次延迟的进度回调，避免它覆盖“朗读中”状态。
                    // 用户暂停时也不要让进度把“已暂停”覆盖掉。
                    if (_synthesizing && !_tts.IsPaused)
                    {
                        var suffix = _prefetchActive ? " · 预合成下一章" : "";
                        var preSynthesize = _tts.IsFullPreSynthesisRun ? " · 完整预合成" : "";
                        TtsStatusText.Text = $"正在合成 {p.Done}/{p.Total}{suffix}{preSynthesize}";
                    }
                });
            try
            {
                await _tts.SpeakAsync(
                    text,
                    voice.Id,
                    SpeedSlider.Value,
                    progress,
                    speakToken,
                    segmentVoices);
            }
            finally
            {
                _synthesizing = false;
            }
            TtsStatusText.Text = "朗读中…";
            if (mode == TtsMode.Chapter && StartPrefetchNextChapter(voice.Id, SpeedSlider.Value))
            {
                TtsStatusText.Text = "朗读中…（后台预合成下一章）";
            }
            // 播放可能还在继续，等待 PlaybackEnded 或用户停止。
        }
        catch (OperationCanceledException)
        {
            _ttsMode = TtsMode.None;
            ClearTrackingHighlight();
            ResetTtsState();
            TtsStatusText.Text = "已停止";
        }
        catch (NativeException ex) when (ex.Code == "TTS_CANCELLED")
        {
            _ttsMode = TtsMode.None;
            ClearTrackingHighlight();
            ResetTtsState();
            TtsStatusText.Text = "已停止";
        }
        catch (NativeException ex)
        {
            _ttsMode = TtsMode.None;
            CancelPrefetch();
            ClearTrackingHighlight();
            ResetTtsState();
            TtsStatusText.Text = "朗读失败";
            await Dialogs.ShowErrorAsync(XamlRoot, "朗读失败", ex.Message);
        }
        catch (Exception ex)
        {
            _ttsMode = TtsMode.None;
            CancelPrefetch();
            ClearTrackingHighlight();
            ResetTtsState();
            TtsStatusText.Text = "朗读失败";
            await Dialogs.ShowErrorAsync(XamlRoot, "朗读失败", ex.Message);
        }
    }

    private async Task<IReadOnlyList<string>?> BuildMultiVoiceAsync(string text, string narratorVoice, CancellationToken token)
    {
        var segments = TextChunker.SplitSegments(text, 160);
        if (segments.Count == 0)
        {
            return null;
        }
        var quoteFlags = ComputeQuoteFlags(text, segments);

        List<string> roles;
        try
        {
            roles = await Task.Run(() =>
                ReaderNative.AnalyzeRoles(
                    segments.Select(segment => segment.Text).ToList(),
                    text,
                    quoteFlags), token);
            token.ThrowIfCancellationRequested();
        }
        catch (OperationCanceledException)
        {
            throw;
        }
        catch
        {
            roles = HeuristicRoles(segments, text, quoteFlags);
        }
        if (roles.Count != segments.Count)
        {
            roles = HeuristicRoles(segments, text, quoteFlags);
        }

        var maleVoice = _voices.FirstOrDefault(item => item.Id == "白桦")?.Id ?? narratorVoice;
        var femaleVoice = _voices.FirstOrDefault(item => item.Id == "冰糖")?.Id ?? narratorVoice;
        var voices = new List<string>(roles.Count);
        foreach (var role in roles)
        {
            voices.Add(role switch
            {
                "male" => maleVoice,
                "elder_male" => maleVoice,
                "elder" => maleVoice,
                "female" => femaleVoice,
                "elder_female" => femaleVoice,
                "child" => femaleVoice,
                _ => narratorVoice,
            });
        }
        return voices;
    }

    private static List<bool> ComputeQuoteFlags(string text, IReadOnlyList<TextSegment> segments)
    {
        var dialogueSpans = FindQuoteSpans(text)
            .Where(span => IsDialogueSpan(text, span.Start, span.End))
            .ToList();
        var flags = new List<bool>(segments.Count);
        foreach (var segment in segments)
        {
            var segmentEnd = segment.Start + segment.Length;
            if (segment.Length <= 0)
            {
                flags.Add(false);
                continue;
            }
            // 只有一半以上的字符落在对话引号内才算对话；旁白里夹一句短引用仍按旁白读。
            var covered = 0;
            foreach (var span in dialogueSpans)
            {
                var overlapStart = Math.Max(segment.Start, span.Start);
                var overlapEnd = Math.Min(segmentEnd, span.End + 1);
                if (overlapEnd > overlapStart)
                {
                    covered += overlapEnd - overlapStart;
                }
            }
            flags.Add(covered * 2 >= segment.Length);
        }
        return flags;
    }

    /// <summary>
    /// 找出成对的引号区间；遇到换行时把未闭合引号按“到段尾”结算，
    /// 避免漏写闭引号的一段把后面整章旁白都吞进对话。
    /// </summary>
    private static List<(int Start, int End)> FindQuoteSpans(string text)
    {
        var spans = new List<(int Start, int End)>();
        var stack = new Stack<(int Start, char Open)>();

        void CloseParagraph(int until)
        {
            while (stack.Count > 0)
            {
                var open = stack.Pop();
                if (until > open.Start + 1)
                {
                    spans.Add((open.Start, until));
                }
            }
        }

        for (var i = 0; i < text.Length; i++)
        {
            var ch = text[i];
            if (ch is '\n' or '\r')
            {
                CloseParagraph(i);
            }
            else if (ch is '“' or '「' or '『')
            {
                stack.Push((i, ch));
            }
            else if (ch is '”' or '」' or '』')
            {
                if (stack.Count > 0)
                {
                    var open = stack.Pop();
                    if (i > open.Start + 1)
                    {
                        spans.Add((open.Start, i));
                    }
                }
            }
            else if (ch == '"')
            {
                if (stack.Count > 0 && stack.Peek().Open == '"')
                {
                    var open = stack.Pop();
                    if (i > open.Start + 1)
                    {
                        spans.Add((open.Start, i));
                    }
                }
                else
                {
                    stack.Push((i, ch));
                }
            }
        }
        CloseParagraph(text.Length);
        return spans;
    }

    /// <summary>
    /// 区分“对话引号”和行文中的引用词/术语/书名：只有引号内含句末标点、
    /// 引号后有“说/道/声音”等提示、引号前是冒号，或独占段落开头且以句末标点结尾，
    /// 才按角色对白处理。这样 `所谓“内卷式竞争”`、`“World Health Organization”`
    /// 不会被误判成对白，旁白识别更准。
    /// </summary>
    private static bool IsDialogueSpan(string text, int start, int end)
    {
        if (end - start - 1 <= 0)
        {
            return false;
        }
        var content = text.Substring(start + 1, end - start - 1);
        var beforeStart = Math.Max(0, start - 40);
        var before = text.Substring(beforeStart, start - beforeStart).TrimEnd();
        var afterLength = Math.Min(48, text.Length - end - 1);
        var after = afterLength > 0 ? text.Substring(end + 1, afterLength) : "";
        var containsSentencePunctuation = content.Any(ch => "。！？；…".Contains(ch));
        var trimmed = content.TrimEnd('”', '」', '』', ' ', '\u3000');
        var endsWithTerminal = trimmed.Length > 0 && "。！？…；!?;".Contains(trimmed[^1]);
        string[] attributes = { "说", "道", "问", "喊", "叫", "答", "声音", "开口", "回答", "低语", "咕哝" };
        var attributedAfter = attributes.Any(after.Contains);
        var colonBefore = before.EndsWith('：') || before.EndsWith(':');
        var atParagraphStart = before.Length == 0
            || before.EndsWith('\n')
            || before.EndsWith('\r')
            || before.EndsWith('\u3000');
        return containsSentencePunctuation
            || attributedAfter
            || colonBefore
            || (atParagraphStart && endsWithTerminal);
    }

    private static readonly string[] FemaleHints =
    {
        "她", "母亲", "妈妈", "婶婶", "阿姨", "姐姐", "妹妹", "奶奶", "外婆", "女孩", "女人",
        "姑娘", "少女", "女子", "妻子", "夫人", "小姐",
    };

    private static readonly string[] MaleHints =
    {
        "他", "父亲", "爸爸", "叔叔", "哥哥", "弟弟", "爷爷", "外公", "男孩", "男人", "少年",
        "男子", "丈夫", "先生", "老头", "老爷子",
    };

    private static readonly string[] SpeechVerbs =
    {
        "说道", "说", "道", "问道", "问", "喊道", "喊", "叫道", "叫", "答道", "答", "回答",
        "开口", "低声", "轻声", "声音", "笑道", "笑着", "叹道", "嘀咕", "嘟囔", "解释道",
    };

    /// <summary>取文本里最后出现的性别线索（越靠近对白越可能是说话人）。</summary>
    private static string? LastGenderMention(string text)
    {
        var femaleAt = -1;
        var maleAt = -1;
        foreach (var hint in FemaleHints)
        {
            var position = text.LastIndexOf(hint, StringComparison.Ordinal);
            if (position > femaleAt)
            {
                femaleAt = position;
            }
        }
        foreach (var hint in MaleHints)
        {
            var position = text.LastIndexOf(hint, StringComparison.Ordinal);
            if (position > maleAt)
            {
                maleAt = position;
            }
        }
        if (femaleAt >= 0 && femaleAt >= maleAt)
        {
            return "female";
        }
        return maleAt >= 0 ? "male" : null;
    }

    /// <summary>从“她低声说 / 他问道 / 母亲的声音”这类提示语判断说话人性别。</summary>
    private static string? AttributionGender(string text)
    {
        foreach (var verb in SpeechVerbs)
        {
            var searchFrom = 0;
            while (true)
            {
                var position = text.IndexOf(verb, searchFrom, StringComparison.Ordinal);
                if (position < 0)
                {
                    break;
                }
                var beforeStart = Math.Max(0, position - 6);
                var before = text.Substring(beforeStart, position - beforeStart);
                var gender = LastGenderMention(before);
                if (gender is not null)
                {
                    return gender;
                }
                searchFrom = position + verb.Length;
                if (searchFrom >= text.Length)
                {
                    break;
                }
            }
        }
        return LastGenderMention(text);
    }

    /// <summary>
    /// 规则回退：非引号片段一律旁白；引号片段用“提示语/最近的性别线索”判男女。
    /// （优先使用 Rust 侧的 AI/规则分析，这里只是接口失败时的兜底。）
    /// </summary>
    private static List<string> HeuristicRoles(
        IReadOnlyList<TextSegment> segments,
        string context,
        IReadOnlyList<bool> quoteFlags)
    {
        var roles = new List<string>(segments.Count);
        for (var index = 0; index < segments.Count; index++)
        {
            var segment = segments[index];
            var hasDialogue = index < quoteFlags.Count && quoteFlags[index];
            if (!hasDialogue)
            {
                roles.Add("narrator");
                continue;
            }

            var window = context;
            var found = context.IndexOf(segment.Text, StringComparison.Ordinal);
            if (found >= 0)
            {
                var start = Math.Max(0, found - 180);
                var end = Math.Min(context.Length, found + segment.Text.Length + 260);
                window = context.Substring(start, end - start);
            }
            var gender = AttributionGender(window)
                ?? LastGenderMention(segment.Text)
                ?? LastGenderMention(window);
            roles.Add(gender ?? (index % 2 == 0 ? "female" : "male"));
        }
        return roles;
    }

    private async void SpeakPage_Click(object sender, RoutedEventArgs e)
    {
        await SpeakPageFromBlockAsync(-1);
    }

    /// <summary>
    /// 朗读当前可视页（从 startBlock 开始；-1 表示从当前视口第一段开始）。
    /// 连续朗读开启时，该页播完会自动向下翻一页继续朗读。
    /// </summary>
    private async Task SpeakPageFromBlockAsync(int startBlock)
    {
        var visible = GetVisibleText(startBlock);
        // 如果上次在这里停止过，优先从停止位置继续，而不是重读整页。
        if (startBlock < 0
            && _resumeChapter == _viewModel.ChapterIndex
            && _resumeOffset >= visible.BaseOffset
            && _resumeOffset < visible.BaseOffset + visible.Text.Length)
        {
            var relative = _resumeOffset - visible.BaseOffset;
            _pageEndBlock = visible.LastBlock;
            await SpeakAsync(visible.Text.Substring(relative), TtsMode.Page, _resumeOffset);
            return;
        }

        _pageEndBlock = visible.LastBlock;
        await SpeakAsync(visible.Text, TtsMode.Page, visible.BaseOffset);
        if (ContinuousCheck.IsChecked == true
            && visible.LastBlock >= _blocks.Count - 2)
        {
            // 快读到本章末尾时，顺便预合成下一章。
            if (VoiceCombo.SelectedItem is VoiceDto voice)
            {
                StartPrefetchNextChapter(voice.Id, SpeedSlider.Value);
            }
        }
    }

    /// <summary>当前页朗读完成后，自动翻到下一页继续。</summary>
    private async Task ContinuePageAsync()
    {
        if (ContinuousCheck.IsChecked != true)
        {
            return;
        }

        var nextBlock = _pageEndBlock + 1;
        if (nextBlock >= _blocks.Count)
        {
            await ContinueToNextChapterPageAsync();
            return;
        }

        TtsStatusText.Text = "继续下一页…";
        _blocks[nextBlock].StartBringIntoView(new BringIntoViewOptions
        {
            AnimationDesired = false,
            VerticalAlignmentRatio = 0.0,
        });
        await Task.Delay(250);
        await SpeakPageFromBlockAsync(nextBlock);
    }

    private async Task ContinueToNextChapterPageAsync()
    {
        if (ContinuousCheck.IsChecked != true)
        {
            TtsStatusText.Text = "本章朗读完成";
            return;
        }

        var nextChapter = _viewModel.ChapterIndex + 1;
        if (nextChapter >= _viewModel.Chapters.Count)
        {
            TtsStatusText.Text = "全书朗读完成";
            return;
        }

        SaveImmediately();
        TtsStatusText.Text = "继续下一章…";
        await LoadChapterAsync(nextChapter);
        await Task.Delay(150);
        RestoreOffset(0);
        await SpeakPageFromBlockAsync(0);
    }

    private async void SpeakChapter_Click(object sender, RoutedEventArgs e)
    {
        var fullText = string.Join("\n\n", _viewModel.Chapter?.Paragraphs ?? new List<string>());
        var resume = 0;
        if (_resumeChapter == _viewModel.ChapterIndex
            && _resumeOffset > 0
            && _resumeOffset < fullText.Length)
        {
            resume = _resumeOffset;
            TtsStatusText.Text = "从上次停止位置继续…";
        }
        var text = resume > 0 ? fullText.Substring(resume) : fullText;
        await SpeakAsync(text, TtsMode.Chapter, resume);
    }

    /// <summary>
    /// 本章音频入队完成后，在后台把下一章的音频逐块合成进缓存（不播放）。
    /// 这样本章还在播放时，下一章已经基本准备好；连续朗读切换章节时几乎无等待。
    /// </summary>
    private bool StartPrefetchNextChapter(string voiceId, double speed)
    {
        if (_multiVoice)
        {
            return false;
        }
        var nextIndex = _viewModel.ChapterIndex + 1;
        if (ContinuousCheck.IsChecked != true || nextIndex < 0 || nextIndex >= _viewModel.Chapters.Count)
        {
            return false;
        }
        // 同一目标已经在预合成（或已经完成），不要取消重来。
        if (_prefetchCts is not null && _prefetchChapterIndex == nextIndex)
        {
            return true;
        }

        CancelPrefetch();
        var bookId = _viewModel.BookId;
        if (string.IsNullOrEmpty(bookId))
        {
            return false;
        }

        var cts = new CancellationTokenSource();
        _prefetchCts = cts;
        _prefetchChapterIndex = nextIndex;
        _prefetchActive = true;
        var token = cts.Token;
        _ = Task.Run(async () =>
        {
            try
            {
                // 给当前章的交互式合成让出一点启动缓冲，再开始预合成。
                await Task.Delay(600, token);
                var chapter = ReaderNative.GetChapter(bookId, nextIndex);
                var segments = TextChunker.SplitSegments(string.Join("\n\n", chapter.Paragraphs), 160);
                // 与播放时使用同样的“合成块”规则，缓存键才能命中。
                var chunks = TtsService.BuildChunksForPrefetch(segments, voiceId);
                foreach (var chunk in chunks)
                {
                    token.ThrowIfCancellationRequested();
                    for (var attempt = 0; ; attempt++)
                    {
                        token.ThrowIfCancellationRequested();
                        try
                        {
                            ReaderNative.Synthesize(chunk.Text, chunk.VoiceId, 1.0);
                            break;
                        }
                        catch (NativeException ex) when (ex.Code == "TTS_BUSY" && attempt < 120)
                        {
                            // 用户正在交互式合成时让路，稍后重试。
                            await Task.Delay(200, token);
                        }
                        catch (NativeException)
                        {
                            // 配置/额度/网络问题：静默停止预合成，不影响当前朗读。
                            return;
                        }
                    }
                    await Task.Delay(400, token);
                }
            }
            catch (OperationCanceledException)
            {
                // 用户停止/切章/关闭页面，正常退出。
            }
            catch
            {
                // 预合成失败不影响当前朗读。
            }
            finally
            {
                DispatcherQueue.TryEnqueue(() =>
                {
                    if (ReferenceEquals(_prefetchCts, cts))
                    {
                        _prefetchActive = false;
                    }
                });
            }
        }, token);
        return true;
    }

    private void CancelPrefetch()
    {
        var cts = _prefetchCts;
        _prefetchCts = null;
        _prefetchActive = false;
        _prefetchChapterIndex = -1;
        if (cts is null)
        {
            return;
        }
        try
        {
            cts.Cancel();
        }
        catch
        {
            // 忽略取消异常。
        }
    }

    private void Pause_Click(object sender, RoutedEventArgs e)
    {
        // 以 TogglePause 的返回值判断状态，避免 MediaPlayer 状态异步切换导致按钮/文案错乱。
        var paused = _tts.TogglePause();
        PauseButton.Content = paused ? "继续" : "暂停";
        if (paused)
        {
            TtsStatusText.Text = "已暂停";
        }
        else if (_ttsBusy)
        {
            TtsStatusText.Text = "朗读中…";
        }
        AutomationProperties.SetName(PauseButton, paused ? "继续朗读" : "暂停朗读");
    }

    private async void Stop_Click(object sender, RoutedEventArgs e)
    {
        if (_lastSpokenChapter == _viewModel.ChapterIndex)
        {
            _resumeOffset = Math.Max(0, _lastSpokenOffset);
            _resumeChapter = _viewModel.ChapterIndex;
            if (_readerSettings.FollowTts && _resumeOffset > 0)
            {
                // 跟读：停止时把阅读进度固定在最后朗读的句子。
                try
                {
                    await _viewModel.SaveProgressAsync(_resumeOffset);
                }
                catch
                {
                    // 保存失败不影响停止。
                }
            }
        }
        _speakCts?.Cancel();
        CancelPrefetch();
        ClearTrackingHighlight();
        _ttsMode = TtsMode.None;
        _tts.Stop();
        ResetTtsState();
        TtsStatusText.Text = _resumeOffset > 0
            ? "已停止（下次朗读本章会从停止位置继续）"
            : "已停止";
    }

    private void SetTtsBusy(bool busy)
    {
        _ttsBusy = busy;
        var ready = _ttsReady && _voices.Count > 0;
        SpeakPageButton.IsEnabled = !busy && ready;
        SpeakChapterButton.IsEnabled = !busy && ready;
        PauseButton.IsEnabled = busy && _tts.State != MediaPlaybackState.None;
        StopButton.IsEnabled = busy;
    }

    private void ResetTtsState()
    {
        SetTtsBusy(false);
        PauseButton.Content = "暂停";
        AutomationProperties.SetName(PauseButton, "暂停朗读");
    }

    private void OnPlaybackEnded(object? sender, EventArgs e)
    {
        DispatcherQueue.TryEnqueue(async () =>
        {
            var finishedMode = _ttsMode;
            _ttsMode = TtsMode.None;
            if (finishedMode != TtsMode.None)
            {
                _resumeOffset = 0;
                _resumeChapter = -1;
            }
            ClearTrackingHighlight();
            ResetTtsState();
            TtsStatusText.Text = "朗读完成";

            // 「朗读本页」+ 连续朗读：自动向下翻一页继续读；读到章末则进入下一章。
            if (finishedMode == TtsMode.Page)
            {
                if (ContinuousCheck.IsChecked == true)
                {
                    await ContinuePageAsync();
                }
                return;
            }

            // 连续朗读：本章播完且存在下一章时，自动接续下一章。
            if (finishedMode != TtsMode.Chapter
                || ContinuousCheck.IsChecked != true
                || _viewModel.ChapterIndex + 1 >= _viewModel.Chapters.Count)
            {
                return;
            }

            try
            {
                SaveImmediately();
                var nextIndex = _viewModel.ChapterIndex + 1;
                await LoadChapterAsync(nextIndex);
                await Task.Delay(120);
                RestoreOffset(0);
                var paragraphs = _viewModel.Chapter?.Paragraphs ?? new List<string>();
                await SpeakAsync(string.Join("\n\n", paragraphs), TtsMode.Chapter, 0);
            }
            catch (NativeException ex)
            {
                _ttsMode = TtsMode.None;
                TtsStatusText.Text = "自动续读失败";
                await Dialogs.ShowErrorAsync(XamlRoot, "自动续读失败", ex.Message);
            }
            catch (Exception ex)
            {
                _ttsMode = TtsMode.None;
                TtsStatusText.Text = "自动续读失败";
                await Dialogs.ShowErrorAsync(XamlRoot, "自动续读失败", ex.Message);
            }
        });
    }

    private void OnPlaybackFailed(object? sender, string message)
    {
        DispatcherQueue.TryEnqueue(async () =>
        {
            _ttsMode = TtsMode.None;
            ClearTrackingHighlight();
            ResetTtsState();
            TtsStatusText.Text = "播放失败";
            await Dialogs.ShowErrorAsync(XamlRoot, "播放失败", message);
        });
    }
}
