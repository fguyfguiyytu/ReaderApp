using System;
using System.Runtime.InteropServices;

namespace ReaderApp;

/// <summary>
/// Rust 核心库（reader_core.dll）的 P/Invoke 声明。
///
/// 内存所有权：
/// - 所有返回 IntPtr 的函数，其字符串由 Rust 分配（CString::into_raw）；
/// - 必须在 finally 中调用 native_free_string，禁止使用 Marshal.FreeHGlobal；
/// - 传入字符串由 C# 分配，Rust 只读取，不负责释放。
/// </summary>
internal static class NativeMethods
{
    private const string DllName = "reader_core";

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    internal static extern int native_ping();

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    internal static extern IntPtr native_import_book([MarshalAs(UnmanagedType.LPUTF8Str)] string path);

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    internal static extern IntPtr native_get_books();

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    internal static extern IntPtr native_get_book([MarshalAs(UnmanagedType.LPUTF8Str)] string bookId);

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    internal static extern IntPtr native_get_chapter(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string bookId,
        int index);

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    internal static extern IntPtr native_search_book(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string bookId,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string query,
        int limit);

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    internal static extern IntPtr native_get_toc([MarshalAs(UnmanagedType.LPUTF8Str)] string bookId);

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    internal static extern IntPtr native_get_reader_settings();

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    internal static extern IntPtr native_set_reader_settings([MarshalAs(UnmanagedType.LPUTF8Str)] string json);

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    internal static extern IntPtr native_list_bookmarks([MarshalAs(UnmanagedType.LPUTF8Str)] string bookId);

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    internal static extern IntPtr native_add_bookmark([MarshalAs(UnmanagedType.LPUTF8Str)] string json);

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    internal static extern IntPtr native_delete_bookmark(long id);

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    internal static extern IntPtr native_delete_book([MarshalAs(UnmanagedType.LPUTF8Str)] string bookId);

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    internal static extern IntPtr native_save_progress(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string bookId,
        int chapter,
        int offset);

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    internal static extern IntPtr native_load_progress([MarshalAs(UnmanagedType.LPUTF8Str)] string bookId);

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    internal static extern IntPtr native_get_tts_config();

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    internal static extern IntPtr native_set_tts_config([MarshalAs(UnmanagedType.LPUTF8Str)] string json);

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    internal static extern IntPtr native_list_voices();

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    internal static extern IntPtr native_analyze_roles([MarshalAs(UnmanagedType.LPUTF8Str)] string json);

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    internal static extern IntPtr native_synthesize(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string text,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string voiceId,
        double lengthScale);

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    internal static extern IntPtr native_cancel_synthesize();

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    internal static extern IntPtr native_start_webui(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string host,
        int port);

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    internal static extern IntPtr native_stop_webui();

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    internal static extern IntPtr native_webui_status();

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    internal static extern IntPtr native_webui_playback_status();

    /// <summary>释放 Rust 分配的字符串。传入 IntPtr.Zero 安全。</summary>
    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    internal static extern void native_free_string(IntPtr ptr);
}
