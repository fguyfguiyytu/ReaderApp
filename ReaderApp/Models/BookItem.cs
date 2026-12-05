using System;
using System.IO;
using Microsoft.UI.Xaml.Media.Imaging;

namespace ReaderApp.Models;

/// <summary>书架卡片使用的展示模型。</summary>
public sealed class BookItem
{
    public string Id { get; }
    public string Title { get; }
    public string AuthorText { get; }
    public string ProgressText { get; }
    public string Initial { get; }
    public BitmapImage? CoverImage { get; }

    public BookItem(BookDto book)
    {
        Id = book.Id;
        Title = string.IsNullOrWhiteSpace(book.Title) ? "未命名书籍" : book.Title;
        AuthorText = string.IsNullOrWhiteSpace(book.Author) ? "未知作者" : book.Author!;
        ProgressText = book.ChapterCount > 0
            ? $"共 {book.ChapterCount} 章 · 已读第 {Math.Clamp(book.LastChapterIndex + 1, 1, book.ChapterCount)} 章"
            : "无章节";
        Initial = Title.Length > 0 ? Title.Substring(0, 1) : "书";
        if (!string.IsNullOrWhiteSpace(book.CoverPath) && File.Exists(book.CoverPath))
        {
            try
            {
                CoverImage = new BitmapImage(new Uri(book.CoverPath));
            }
            catch
            {
                CoverImage = null;
            }
        }
    }

    /// <summary>供无障碍（Narrator）与自动化测试使用：列表项读出书名而不是类型名。</summary>
    public override string ToString() => Title;
}
