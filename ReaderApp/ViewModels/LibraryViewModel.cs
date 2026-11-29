using System.Collections.ObjectModel;
using System.Threading.Tasks;
using CommunityToolkit.Mvvm.ComponentModel;
using ReaderApp.Models;
using ReaderApp.Services;

namespace ReaderApp.ViewModels;

public partial class LibraryViewModel : ObservableObject
{
    public ObservableCollection<BookItem> Books { get; } = new();

    [ObservableProperty]
    private bool _isLoading;

    public async Task ReloadAsync()
    {
        IsLoading = true;
        try
        {
            var books = await Task.Run(ReaderNative.GetBooks);
            Books.Clear();
            foreach (var book in books)
            {
                Books.Add(new BookItem(book));
            }
        }
        finally
        {
            IsLoading = false;
        }
    }
}
