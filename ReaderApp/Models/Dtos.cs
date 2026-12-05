using System.Collections.Generic;

namespace ReaderApp.Models;

public sealed class BookDto
{
    public string Id { get; set; } = "";
    public string Title { get; set; } = "";
    public string? Author { get; set; }
    public string? CoverPath { get; set; }
    public int ChapterCount { get; set; }
    public string? Language { get; set; }
    public string AddedAt { get; set; } = "";
    public int LastChapterIndex { get; set; }
    public int ProgressPercent { get; set; }
}

public sealed class ChapterSummaryDto
{
    public int Index { get; set; }
    public string Title { get; set; } = "";
    public int CharCount { get; set; }
}

public sealed class BookDetailDto
{
    public string Id { get; set; } = "";
    public string Title { get; set; } = "";
    public string? Author { get; set; }
    public string? CoverPath { get; set; }
    public string? Language { get; set; }
    public List<ChapterSummaryDto> Chapters { get; set; } = new();
}

public sealed class ChapterDto
{
    public int Index { get; set; }
    public string Title { get; set; } = "";
    public List<string> Paragraphs { get; set; } = new();
    public int CharCount { get; set; }
}

public sealed class SearchResultDto
{
    public int ChapterIndex { get; set; }
    public string ChapterTitle { get; set; } = "";
    public int CharOffset { get; set; }
    public int MatchLength { get; set; }
    public string Snippet { get; set; } = "";
    public bool MatchInTitle { get; set; }
}

public sealed class TocItemDto
{
    public string Label { get; set; } = "";
    public string DisplayLabel { get; set; } = "";
    public int ChapterIndex { get; set; }
    public int CharOffset { get; set; }
    public bool IsAnchor { get; set; }

    public override string ToString() => DisplayLabel;
}

public sealed class BookmarkDto
{
    public long Id { get; set; }
    public string BookId { get; set; } = "";
    public int ChapterIndex { get; set; }
    public string ChapterTitle { get; set; } = "";
    public int CharOffset { get; set; }
    public string? Note { get; set; }
    public string CreatedAt { get; set; } = "";
}

public sealed class BookmarkInputDto
{
    public string BookId { get; set; } = "";
    public int ChapterIndex { get; set; }
    public int CharOffset { get; set; }
    public string? Note { get; set; }
}

public sealed class ReaderSettingsDto
{
    public string FontFamily { get; set; } = "Microsoft YaHei UI";
    public double FontSize { get; set; } = 18;
    public double LineHeight { get; set; } = 34;
    public double Margin { get; set; } = 36;
    public string Theme { get; set; } = "dark";
    public bool FollowTts { get; set; }
    public bool WordTracking { get; set; }
}

public sealed class ProgressDto
{
    public int ChapterIndex { get; set; }
    public int CharOffset { get; set; }
}

public sealed class VoiceDto
{
    public string Id { get; set; } = "";
    public string DisplayName { get; set; } = "";
    public string ModelPath { get; set; } = "";
    public string? Language { get; set; }
    public string? Quality { get; set; }
}

public sealed class TtsConfigDto
{
    public string Provider { get; set; } = "mimo";
    public bool Configured { get; set; }
    public string? Error { get; set; }
    public string? PiperPath { get; set; }
    public string? VoicesDir { get; set; }
    public string? EspeakDataDir { get; set; }
    public string? DefaultVoiceId { get; set; }
    public string MimoBaseUrl { get; set; } = "";
    public string MimoModel { get; set; } = "";
    public string MimoVoice { get; set; } = "";
    public bool MimoApiKeySet { get; set; }
    public bool MultiVoice { get; set; }
    public string RoleApiBaseUrl { get; set; } = "";
    public string RoleApiModel { get; set; } = "";
    public bool RoleApiKeySet { get; set; }
    public bool FullPreSynthesize { get; set; }
}

public sealed class RoleAnalysisDto
{
    public List<string> Roles { get; set; } = new();
}

public sealed class RoleAnalysisInputDto
{
    public List<string> Segments { get; set; } = new();
    public string Context { get; set; } = "";
    public List<bool> QuoteFlags { get; set; } = new();
}

public sealed class TtsConfigInputDto
{
    public string? Provider { get; set; }
    public string? PiperPath { get; set; }
    public string? VoicesDir { get; set; }
    public string? EspeakDataDir { get; set; }
    public string? DefaultVoiceId { get; set; }
    public string? MimoApiKey { get; set; }
    public string? MimoBaseUrl { get; set; }
    public string? MimoModel { get; set; }
    public string? MimoVoice { get; set; }
    public bool? MultiVoice { get; set; }
    public string? RoleApiBaseUrl { get; set; }
    public string? RoleApiModel { get; set; }
    public string? RoleApiKey { get; set; }
    public bool? FullPreSynthesize { get; set; }
}

public sealed class SynthResultDto
{
    public string Path { get; set; } = "";
    public bool Cached { get; set; }
    public ulong ElapsedMs { get; set; }
}

public sealed class CancelResultDto
{
    public bool Cancelled { get; set; }
}

/// <summary>内嵌 WebUI 启动结果（地址/令牌由 Rust 服务返回）。</summary>
public sealed class WebUiInfoDto
{
    public string Host { get; set; } = "127.0.0.1";
    public int Port { get; set; } = 8757;
    public string Url { get; set; } = "";
    public string? LanUrl { get; set; }
    public string Token { get; set; } = "";
}

public sealed class WebUiStatusDto
{
    public bool Running { get; set; }
    public string? Host { get; set; }
    public int Port { get; set; }
    public string? Url { get; set; }
    public string? LanUrl { get; set; }
}

public sealed class WebUiStopResultDto
{
    public bool Stopped { get; set; }
}

/// <summary>浏览器页面回报的朗读状态（合成进度 / 当前朗读文字）。</summary>
public sealed class WebUiPlaybackDto
{
    public string? State { get; set; }
    public string? BookTitle { get; set; }
    public string? ChapterTitle { get; set; }
    public string? CurrentText { get; set; }
    public int SynthDone { get; set; }
    public int SynthTotal { get; set; }
    public string? Error { get; set; }
    public long UpdatedAt { get; set; }
}

public sealed class WebUiPlaybackWrapperDto
{
    public WebUiPlaybackDto? Playback { get; set; }
}
