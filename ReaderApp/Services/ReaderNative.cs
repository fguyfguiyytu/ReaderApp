using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text.Json;
using ReaderApp.Models;
namespace ReaderApp.Services;

/// <summary>Rust 核心返回的错误（带错误码）。</summary>
public sealed class NativeException : Exception
{
    public string Code { get; }

    public NativeException(string code, string message) : base(message)
    {
        Code = code;
    }
}

/// <summary>
/// ReaderNative 封装所有 P/Invoke：统一处理 JSON 信封、UTF-8 解码与 native_free_string。
/// </summary>
public static class ReaderNative
{
    private static readonly JsonSerializerOptions JsonOptions = new(JsonSerializerDefaults.Web)
    {
        PropertyNameCaseInsensitive = true,
    };

    private sealed class Envelope<T>
    {
        public bool Ok { get; set; }
        public T? Data { get; set; }
        public string? Code { get; set; }
        public string? Error { get; set; }
    }

    /// <summary>调用原生函数并返回 JSON 字符串；指针在这里释放，绝不外泄。</summary>
    private static string Invoke(Func<IntPtr> call)
    {
        var pointer = call();
        if (pointer == IntPtr.Zero)
        {
            throw new NativeException("FFI_NULL", "Rust 核心返回了空指针");
        }
        try
        {
            return Marshal.PtrToStringUTF8(pointer)
                   ?? throw new NativeException("FFI_UTF8", "无法读取 Rust 返回的 UTF-8 字符串");
        }
        finally
        {
            // 内存由 Rust 分配，必须由 native_free_string 释放。
            NativeMethods.native_free_string(pointer);
        }
    }

    private static T Call<T>(Func<IntPtr> call)
    {
        var json = Invoke(call);
        Envelope<T>? envelope;
        try
        {
            envelope = JsonSerializer.Deserialize<Envelope<T>>(json, JsonOptions);
        }
        catch (JsonException ex)
        {
            throw new NativeException("FFI_JSON", $"无法解析原生返回数据：{ex.Message}");
        }
        if (envelope is null)
        {
            throw new NativeException("FFI_JSON", "原生返回数据为空");
        }
        if (!envelope.Ok)
        {
            throw new NativeException(envelope.Code ?? "UNKNOWN", envelope.Error ?? "未知错误");
        }
        return envelope.Data!;
    }

    private static void CallVoid(Func<IntPtr> call)
    {
        var json = Invoke(call);
        using var document = JsonDocument.Parse(json);
        var root = document.RootElement;
        var ok = root.TryGetProperty("ok", out var okElement) && okElement.GetBoolean();
        if (ok)
        {
            return;
        }
        var code = root.TryGetProperty("code", out var codeElement)
            ? codeElement.GetString() ?? "UNKNOWN"
            : "UNKNOWN";
        var message = root.TryGetProperty("error", out var errorElement)
            ? errorElement.GetString() ?? "未知错误"
            : "未知错误";
        throw new NativeException(code, message);
    }

    public static int Ping() => NativeMethods.native_ping();

    public static BookDto ImportBook(string path) =>
        Call<BookDto>(() => NativeMethods.native_import_book(path));

    public static List<BookDto> GetBooks() =>
        Call<List<BookDto>>(NativeMethods.native_get_books);

    public static BookDetailDto GetBook(string bookId) =>
        Call<BookDetailDto>(() => NativeMethods.native_get_book(bookId));

    public static ChapterDto GetChapter(string bookId, int index) =>
        Call<ChapterDto>(() => NativeMethods.native_get_chapter(bookId, index));

    public static List<SearchResultDto> SearchBook(string bookId, string query, int limit = 50) =>
        Call<List<SearchResultDto>>(() => NativeMethods.native_search_book(bookId, query, limit));

    public static void DeleteBook(string bookId) =>
        CallVoid(() => NativeMethods.native_delete_book(bookId));

    public static void SaveProgress(string bookId, int chapter, int offset) =>
        CallVoid(() => NativeMethods.native_save_progress(bookId, chapter, offset));

    public static ProgressDto LoadProgress(string bookId) =>
        Call<ProgressDto>(() => NativeMethods.native_load_progress(bookId));

    public static List<TocItemDto> GetToc(string bookId) =>
        Call<List<TocItemDto>>(() => NativeMethods.native_get_toc(bookId));

    public static ReaderSettingsDto GetReaderSettings() =>
        Call<ReaderSettingsDto>(NativeMethods.native_get_reader_settings);

    public static ReaderSettingsDto SetReaderSettings(ReaderSettingsDto settings) =>
        Call<ReaderSettingsDto>(() => NativeMethods.native_set_reader_settings(
            JsonSerializer.Serialize(settings, JsonOptions)));

    public static List<BookmarkDto> ListBookmarks(string bookId) =>
        Call<List<BookmarkDto>>(() => NativeMethods.native_list_bookmarks(bookId));

    public static BookmarkDto AddBookmark(BookmarkInputDto input) =>
        Call<BookmarkDto>(() => NativeMethods.native_add_bookmark(
            JsonSerializer.Serialize(input, JsonOptions)));

    public static void DeleteBookmark(long id) =>
        CallVoid(() => NativeMethods.native_delete_bookmark(id));

    public static TtsConfigDto GetTtsConfig() =>
        Call<TtsConfigDto>(NativeMethods.native_get_tts_config);

    public static TtsConfigDto SetTtsConfig(TtsConfigInputDto input) =>
        Call<TtsConfigDto>(() => NativeMethods.native_set_tts_config(
            JsonSerializer.Serialize(input, JsonOptions)));

    public static List<VoiceDto> ListVoices() =>
        Call<List<VoiceDto>>(NativeMethods.native_list_voices);

    /// <summary>用第三方 API / MiMo 文本模型判断每句的角色（旁白/男/女/儿童/老人）。</summary>
    public static List<string> AnalyzeRoles(
        IReadOnlyList<string> segments,
        string context,
        IReadOnlyList<bool> quoteFlags)
    {
        var input = new RoleAnalysisInputDto
        {
            Segments = segments.ToList(),
            Context = context,
            QuoteFlags = quoteFlags.ToList(),
        };
        var json = JsonSerializer.Serialize(input, JsonOptions);
        var result = Call<RoleAnalysisDto>(() => NativeMethods.native_analyze_roles(json));
        return result.Roles;
    }

    public static SynthResultDto Synthesize(string text, string voiceId, double lengthScale) =>
        Call<SynthResultDto>(() => NativeMethods.native_synthesize(text, voiceId, lengthScale));

    public static bool CancelSynthesize() =>
        Call<CancelResultDto>(NativeMethods.native_cancel_synthesize).Cancelled;

    /// <summary>启动内嵌 WebUI（在桌面版进程内运行，无需脚本/额外 exe）。</summary>
    public static WebUiInfoDto StartWebUi(string host, int port = 8757) =>
        Call<WebUiInfoDto>(() => NativeMethods.native_start_webui(host, port));

    public static bool StopWebUi() =>
        Call<WebUiStopResultDto>(NativeMethods.native_stop_webui).Stopped;

    public static WebUiStatusDto GetWebUiStatus() =>
        Call<WebUiStatusDto>(NativeMethods.native_webui_status);

    /// <summary>浏览器页面最近一次回报的朗读状态（无状态时为 null）。</summary>
    public static WebUiPlaybackDto? GetWebUiPlaybackStatus() =>
        Call<WebUiPlaybackWrapperDto>(NativeMethods.native_webui_playback_status).Playback;
}
