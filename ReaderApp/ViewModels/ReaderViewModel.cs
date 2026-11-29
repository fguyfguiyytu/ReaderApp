using System.Collections.ObjectModel;
using System.Threading.Tasks;
using CommunityToolkit.Mvvm.ComponentModel;
using ReaderApp.Models;
using ReaderApp.Services;

namespace ReaderApp.ViewModels;

public partial class ReaderViewModel : ObservableObject
{
    [ObservableProperty]
    private string _bookId = "";

    [ObservableProperty]
    private string _bookTitle = "";

    [ObservableProperty]
    private string _chapterTitle = "";

    [ObservableProperty]
    private int _chapterIndex;

    [ObservableProperty]
    private bool _isLoading;

    public BookDetailDto? Detail { get; private set; }

    public ChapterDto? Chapter { get; private set; }

    public ObservableCollection<ChapterSummaryDto> Chapters { get; } = new();

    public async Task LoadBookAsync(string bookId)
    {
        BookId = bookId;
        var detail = await Task.Run(() => ReaderNative.GetBook(bookId));
        Detail = detail;
        BookTitle = detail.Title;
        Chapters.Clear();
        foreach (var chapter in detail.Chapters)
        {
            Chapters.Add(chapter);
        }
    }

    public async Task LoadChapterAsync(int index)
    {
        IsLoading = true;
        try
        {
            var chapter = await Task.Run(() => ReaderNative.GetChapter(BookId, index));
            Chapter = chapter;
            ChapterIndex = chapter.Index;
            ChapterTitle = chapter.Title;
        }
        finally
        {
            IsLoading = false;
        }
    }

    public Task<ProgressDto> LoadProgressAsync() =>
        Task.Run(() => ReaderNative.LoadProgress(BookId));

    public Task SaveProgressAsync(int offset) =>
        Task.Run(() => ReaderNative.SaveProgress(BookId, ChapterIndex, offset));
}
