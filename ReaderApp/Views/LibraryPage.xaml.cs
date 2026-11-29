using System;
using System.Collections.Generic;
using System.Linq;
using Microsoft.UI.Xaml;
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
}
