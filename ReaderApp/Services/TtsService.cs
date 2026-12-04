using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using Microsoft.UI.Dispatching;
using ReaderApp.Models;
using Windows.Media.Core;
using Windows.Media.Playback;

namespace ReaderApp.Services;

/// <summary>朗读进度对应的文本区间（相对于传给 SpeakAsync 的文本）。</summary>
public sealed class TtsTextPositionEventArgs : EventArgs
{
    public TtsTextPositionEventArgs(
        int start,
        int length,
        double durationSeconds = 0,
        double progress = 1.0)
    {
        Start = start;
        Length = length;
        DurationSeconds = durationSeconds;
        Progress = progress;
    }

    public int Start { get; }

    public int Length { get; }

    /// <summary>当前句所在的合成块总时长（用于逐字跟踪参考）。</summary>
    public double DurationSeconds { get; }

    /// <summary>当前句在本句内的播放进度 0–1（按块时长与字数插值）。</summary>
    public double Progress { get; }
}

/// <summary>
/// 合成块：把同一音色的相邻短句合并成一段文本再送去合成。
///
/// MiMo 单次请求有约 3–4 秒的固定开销（与文本长度关系不大），逐句合成时吞吐只比实时略快，
/// 网络一抖动就会缓存枯竭、出现“听一会停一会”。合并成 ~180 字的块后，请求数减少到 1/3 左右，
/// 合成速度可达实时的 3 倍以上，播放更连续。
/// 代价：块内各句的起止时间按字数比例插值（中文字数与时长大致线性）。
/// </summary>
public sealed class SpeechChunk
{
    public string VoiceId { get; set; } = "";
    public string Text { get; set; } = "";
    public List<TextSegment> Segments { get; } = new();
    public int TotalChars { get; set; }
}

/// <summary>
/// 朗读服务：按“合成块”合成 WAV，边合成边加入 MediaPlaybackList 播放。
/// 播放位置由定时器换算到句/字，通过 TextPositionChanged 通知 UI 做文字跟踪。
/// 所有 MediaPlayer 操作都在 UI 线程执行（调用方需从 UI 线程 await）。
/// </summary>
public sealed class TtsService : IDisposable
{
    private readonly MediaPlayer _player = new();
    private MediaPlaybackList? _list;
    private CancellationTokenSource? _cts;
    private bool _disposed;
    private bool _synthesisCompleted;
    private double _playbackRate = 1.0;
    private readonly List<double> _itemDurations = new();
    private List<SpeechChunk> _chunks = new();
    private DispatcherQueueTimer? _trackTimer;
    private int _lastReportedSegmentStart = -1;
    private DateTime _lastTimelineLog = DateTime.MinValue;

    /// <summary>合成块合并上限（字符数）。</summary>
    public const int MaxChunkChars = 180;

    /// <summary>合成块最多包含的句子数。</summary>
    public const int MaxChunkSegments = 4;

    /// <summary>开始播放前需要攒够的音频秒数。</summary>
    public double InitialBufferSeconds { get; set; } = 15.0;

    /// <summary>当前播放倍率。</summary>
    public double PlaybackRate => _playbackRate;

    /// <summary>整段朗读播放完毕。</summary>
    public event EventHandler? PlaybackEnded;

    /// <summary>播放失败（参数为中文错误信息）。</summary>
    public event EventHandler<string>? PlaybackFailed;

    /// <summary>当前正在播放的文本区间发生变化（按句跟踪）。</summary>
    public event EventHandler<TtsTextPositionEventArgs>? TextPositionChanged;

    /// <summary>第一句音频已开始播放（用于尽早启动下一章预合成）。</summary>
    public event EventHandler? PlaybackStarted;

    public TtsService()
    {
        _player.AutoPlay = false;
        _player.PlaybackSession.PlaybackStateChanged += OnPlaybackStateChanged;
        _player.MediaEnded += OnMediaEnded;
        _player.MediaFailed += OnMediaFailed;
    }

    /// <summary>
    /// 播放器回调：窗口关闭/Dispose 后仍可能收到原生回调，
    /// 此时访问 _player 会抛 ObjectDisposedException 并可能导致进程崩溃，必须直接忽略。
    /// </summary>
    private void OnPlaybackStateChanged(MediaPlaybackSession sender, object args)
    {
        if (_disposed)
        {
            return;
        }
        try
        {
            Trace($"state={sender.PlaybackState} position={sender.Position.TotalSeconds:0.00}");
        }
        catch
        {
            // 播放器已销毁，忽略。
        }
    }

    private void OnMediaEnded(MediaPlayer sender, object args)
    {
        if (_disposed)
        {
            return;
        }
        try
        {
            // 边合成边播放时，第一块可能在后续块合成完成前就播完；
            // 只有全部块都已入队后的 MediaEnded 才算真正朗读完成。
            if (_synthesisCompleted)
            {
                PlaybackEnded?.Invoke(this, EventArgs.Empty);
            }
        }
        catch
        {
            // 事件处理异常不能跨原生回调抛出，否则会直接终止进程。
        }
    }

    private void OnMediaFailed(MediaPlayer sender, MediaPlayerFailedEventArgs args)
    {
        if (_disposed)
        {
            return;
        }
        try
        {
            PlaybackFailed?.Invoke(this, $"音频播放失败：{args.ErrorMessage}");
        }
        catch
        {
            // 同上：吞掉异常，避免闪退。
        }
    }

    private bool _userPaused;

    /// <summary>设置 READER_DEBUG_TTS=1 时把合成/播放时间线写入 %TEMP%\reader-tts.log。</summary>
    private static readonly bool TtsDebug =
        Environment.GetEnvironmentVariable("READER_DEBUG_TTS") == "1";

    private static void Trace(string message)
    {
        if (!TtsDebug)
        {
            return;
        }
        try
        {
            File.AppendAllText(
                Path.Combine(Path.GetTempPath(), "reader-tts.log"),
                $"{DateTime.Now:HH:mm:ss.fff} {message}{Environment.NewLine}");
        }
        catch
        {
            // 调试日志失败不影响播放。
        }
    }

    public MediaPlaybackState State => _player.PlaybackSession.PlaybackState;

    public bool IsPaused => _userPaused || State == MediaPlaybackState.Paused;

    /// <summary>并行合成数：MiMo 可并发 HTTP；Piper 串行。</summary>
    public int MaxParallelSynthesis { get; set; } = 3;

    /// <summary>先合成完整当前页/章再开始播放；仅对短内容生效（长章自动改为边合成边播）。</summary>
    public bool PreSynthesizeAll { get; set; }

    /// <summary>本次朗读是否真的在完整预合成（长章不会走这条路径）。</summary>
    public bool IsFullPreSynthesisRun { get; private set; }

    /// <summary>
    /// 设置播放倍率。MiMo 的“语速”不可靠（模型常忽略提示词），
    /// 统一用 MediaPlayer 的播放倍率实现，滑块可实时生效。
    /// </summary>
    public void SetSpeed(double speed)
    {
        _playbackRate = Math.Clamp(speed, 0.5, 2.0);
        ApplyPlaybackRate();
    }

    private void ApplyPlaybackRate()
    {
        try
        {
            _player.PlaybackSession.PlaybackRate = _playbackRate;
        }
        catch
        {
            // 某些系统/媒体会话不支持倍率时忽略，不影响正常播放。
        }
    }

    /// <summary>切换暂停；返回切换后是否处于“用户暂停”状态。</summary>
    public bool TogglePause()
    {
        var state = _player.PlaybackSession.PlaybackState;
        if (state == MediaPlaybackState.Playing)
        {
            // 记住“是用户主动暂停”，后续补合成入队时不能自动重新播放。
            _userPaused = true;
            _player.Pause();
        }
        else if (state == MediaPlaybackState.Paused)
        {
            _userPaused = false;
            _player.Play();
        }
        // 还在合成、尚未开始播放时 no-op，避免误触“暂停”反而启动播放。
        return _userPaused;
    }

    public async Task SpeakAsync(
        string text,
        string voiceId,
        double speed,
        IProgress<(int Done, int Total)>? progress,
        CancellationToken token,
        IReadOnlyList<string>? segmentVoices = null)
    {
        Stop();

        var segments = TextChunker.SplitSegments(text, 160);
        if (segments.Count == 0)
        {
            return;
        }
        // 完整预合成只适合短页/短章；长章若等全部合成会长时间没有声音。
        IsFullPreSynthesisRun = PreSynthesizeAll && segments.Count <= 40;

        var cts = CancellationTokenSource.CreateLinkedTokenSource(token);
        _cts = cts;
        _synthesisCompleted = false;
        _userPaused = false;
        _itemDurations.Clear();
        _lastReportedSegmentStart = -1;
        _chunks = BuildChunks(segments, voiceId, segmentVoices);
        var list = new MediaPlaybackList();
        _list = list;
        list.CurrentItemChanged += (_, _) =>
        {
            if (_disposed)
            {
                return;
            }
            try
            {
                ApplyPlaybackRate();
                Trace($"item-changed index={(int)list.CurrentItemIndex} pos={_player.PlaybackSession.Position.TotalSeconds:0.00}");
            }
            catch
            {
                // 列表已随播放器一起销毁，忽略。
            }
        };
        _player.Source = list;
        // 合成本身保持中性语速，倍率交给播放器，切换语速不用重新合成。
        var lengthScale = 1.0;
        SetSpeed(speed);
        StartTrackTimer();

        try
        {
            var bufferedSeconds = 0.0;
            var playbackStarted = false;
            var completed = 0;
            var batchSize = Math.Max(1, MaxParallelSynthesis);
            var targetBuffer = Math.Max(4.0, InitialBufferSeconds);

            // 并行合成：异步请求按批次发出，再按原顺序入队，既提速又不打乱顺序。
            for (var start = 0; start < _chunks.Count; start += batchSize)
            {
                cts.Token.ThrowIfCancellationRequested();
                var batchEnd = Math.Min(start + batchSize, _chunks.Count);
                var tasks = new List<Task<SynthResultDto>>(batchEnd - start);
                for (var i = start; i < batchEnd; i++)
                {
                    var chunk = _chunks[i];
                    tasks.Add(SynthesizeWithRetryAsync(chunk.Text, chunk.VoiceId, lengthScale, cts.Token));
                }

                var results = await Task.WhenAll(tasks);
                cts.Token.ThrowIfCancellationRequested();
                for (var j = 0; j < results.Length; j++)
                {
                    var index = start + j;
                    list.Items.Add(new MediaPlaybackItem(
                        MediaSource.CreateFromUri(new Uri(results[j].Path))));
                    var duration = WavDurationSeconds(results[j].Path);
                    _itemDurations.Add(duration);
                    bufferedSeconds += duration;
                    completed++;
                    Trace($"add chunk={index} dur={duration:0.00} cached={results[j].Cached} buffered={bufferedSeconds:0.0} state={_player.PlaybackSession.PlaybackState}");
                    progress?.Report((completed, _chunks.Count));

                    // 先攒够一段缓冲再开始播放，避免一开始就断断续续。
                    if (!IsFullPreSynthesisRun
                        && !playbackStarted
                        && !_userPaused
                        && (completed == _chunks.Count || bufferedSeconds >= targetBuffer))
                    {
                        playbackStarted = true;
                        ApplyPlaybackRate();
                        Trace($"play reason=initial-buffer buffered={bufferedSeconds:0.0} target={targetBuffer:0.0}");
                        _player.Play();
                        PlaybackStarted?.Invoke(this, EventArgs.Empty);
                    }
                    else if (playbackStarted
                             && !_userPaused
                             && _player.PlaybackSession.PlaybackState != MediaPlaybackState.Playing
                             && _player.PlaybackSession.PlaybackState != MediaPlaybackState.Paused)
                    {
                        // 缓冲耗尽（处于 None/Buffering）时重新启动播放；用户暂停时绝不重启。
                        Trace($"play reason=buffer-underrun state={_player.PlaybackSession.PlaybackState}");
                        _player.Play();
                    }
                }
            }

            _synthesisCompleted = true;
            Trace($"synthesis-completed chunks={_chunks.Count} segments={segments.Count}");
            if (!playbackStarted && !_userPaused)
            {
                if (list.Items.Count > 0)
                {
                    ApplyPlaybackRate();
                    _player.Play();
                }
                PlaybackStarted?.Invoke(this, EventArgs.Empty);
            }
            else if (list.Items.Count > 0
                     && !_userPaused
                     && _player.PlaybackSession.PlaybackState != MediaPlaybackState.Playing
                     && _player.PlaybackSession.PlaybackState != MediaPlaybackState.Paused)
            {
                _player.Play();
            }
        }
        catch (OperationCanceledException)
        {
            Stop();
            throw;
        }
        catch
        {
            Stop();
            throw;
        }
    }

    /// <summary>把句子按“同一音色 + 字数上限”合并成合成块。</summary>
    private static List<SpeechChunk> BuildChunks(
        IReadOnlyList<TextSegment> segments,
        string defaultVoice,
        IReadOnlyList<string>? segmentVoices)
    {
        var chunks = new List<SpeechChunk>();
        for (var i = 0; i < segments.Count; i++)
        {
            var segment = segments[i];
            var voice = segmentVoices is not null
                        && i < segmentVoices.Count
                        && !string.IsNullOrWhiteSpace(segmentVoices[i])
                ? segmentVoices[i]
                : defaultVoice;
            var last = chunks.Count > 0 ? chunks[^1] : null;
            if (last is not null
                && last.VoiceId == voice
                && last.Segments.Count < MaxChunkSegments
                && last.TotalChars + segment.Text.Length <= MaxChunkChars)
            {
                last.Segments.Add(segment);
                last.Text += segment.Text;
                last.TotalChars += segment.Text.Length;
                continue;
            }
            var chunk = new SpeechChunk { VoiceId = voice };
            chunk.Segments.Add(segment);
            chunk.Text = segment.Text;
            chunk.TotalChars = segment.Text.Length;
            chunks.Add(chunk);
        }
        return chunks;
    }

    /// <summary>供“预合成下一章”复用：返回与播放完全一致的块文本与音色。</summary>
    public static List<SpeechChunk> BuildChunksForPrefetch(
        IReadOnlyList<TextSegment> segments,
        string voiceId)
    {
        return BuildChunks(segments, voiceId, null);
    }

    private void StartTrackTimer()
    {
        if (_trackTimer is null)
        {
            var queue = DispatcherQueue.GetForCurrentThread();
            if (queue is null)
            {
                return;
            }
            _trackTimer = queue.CreateTimer();
            _trackTimer.Interval = TimeSpan.FromMilliseconds(120);
            _trackTimer.IsRepeating = true;
            _trackTimer.Tick += (_, _) =>
            {
                if (_disposed)
                {
                    return;
                }
                try
                {
                    ReportPlaybackPosition();
                }
                catch
                {
                    // 播放器销毁中的定时回调不能抛出异常。
                }
            };
        }
        _trackTimer.Start();
    }

    /// <summary>把当前播放位置换算成“哪一句 + 句内进度”，驱动高亮与逐字跟踪。</summary>
    private void ReportPlaybackPosition()
    {
        var list = _list;
        if (list is null || _chunks.Count == 0)
        {
            return;
        }
        var index = (int)list.CurrentItemIndex;
        if (index < 0 || index >= _chunks.Count)
        {
            return;
        }
        var chunk = _chunks[index];
        var duration = index < _itemDurations.Count ? _itemDurations[index] : 0;
        if (duration <= 0.05 || chunk.TotalChars <= 0)
        {
            return;
        }
        var fraction = Math.Clamp(_player.PlaybackSession.Position.TotalSeconds / duration, 0, 1);
        var mediaPosition = 0.0;
        for (var k = 0; k < index && k < _itemDurations.Count; k++)
        {
            mediaPosition += _itemDurations[k];
        }
        mediaPosition += _player.PlaybackSession.Position.TotalSeconds;
        if ((DateTime.UtcNow - _lastTimelineLog).TotalSeconds >= 1)
        {
            _lastTimelineLog = DateTime.UtcNow;
            Trace($"timeline item={index} pos={_player.PlaybackSession.Position.TotalSeconds:0.00} media={mediaPosition:0.00} state={_player.PlaybackSession.PlaybackState}");
        }
        var charPosition = fraction * chunk.TotalChars;
        var cumulative = 0;
        for (var s = 0; s < chunk.Segments.Count; s++)
        {
            var segment = chunk.Segments[s];
            var length = Math.Max(1, segment.Text.Length);
            var isLast = s == chunk.Segments.Count - 1;
            if (charPosition < cumulative + length || isLast)
            {
                var progress = Math.Clamp((charPosition - cumulative) / length, 0, 1);
                var approximateDuration = duration * length / chunk.TotalChars;
                if (segment.Start != _lastReportedSegmentStart)
                {
                    _lastReportedSegmentStart = segment.Start;
                    Trace($"segment start={segment.Start} len={segment.Length}");
                }
                TextPositionChanged?.Invoke(
                    this,
                    new TtsTextPositionEventArgs(segment.Start, segment.Length, approximateDuration, progress));
                return;
            }
            cumulative += length;
        }
    }

    private static double WavDurationSeconds(string path)
    {
        try
        {
            using var stream = File.OpenRead(path);
            using var reader = new BinaryReader(stream);
            if (Encoding.ASCII.GetString(reader.ReadBytes(4)) != "RIFF")
            {
                return 2.0;
            }
            _ = reader.ReadInt32();
            if (Encoding.ASCII.GetString(reader.ReadBytes(4)) != "WAVE")
            {
                return 2.0;
            }

            var byteRate = 0;
            long dataSize = 0;
            while (stream.Position + 8 <= stream.Length)
            {
                var id = Encoding.ASCII.GetString(reader.ReadBytes(4));
                var size = reader.ReadInt32();
                if (size < 0)
                {
                    break;
                }
                if (id == "fmt ")
                {
                    _ = reader.ReadInt16();
                    _ = reader.ReadInt16();
                    _ = reader.ReadInt32();
                    byteRate = reader.ReadInt32();
                    _ = reader.ReadInt16();
                    _ = reader.ReadInt16();
                    if (size > 16)
                    {
                        stream.Seek(size - 16, SeekOrigin.Current);
                    }
                }
                else if (id == "data")
                {
                    dataSize = size;
                    break;
                }
                else
                {
                    stream.Seek(size + (size % 2), SeekOrigin.Current);
                }
            }
            return byteRate > 0 && dataSize > 0 ? (double)dataSize / byteRate : 2.0;
        }
        catch
        {
            return 2.0;
        }
    }

    /// <summary>
    /// 合成单个块。若后台“预合成下一章”恰好占用 Rust 合成锁（TTS_BUSY），
    /// 自动短暂等待重试，优先保证用户当前播放不失败。
    /// </summary>
    private static async Task<SynthResultDto> SynthesizeWithRetryAsync(
        string chunk,
        string voiceId,
        double lengthScale,
        CancellationToken token)
    {
        for (var attempt = 0; ; attempt++)
        {
            token.ThrowIfCancellationRequested();
            var started = Environment.TickCount64;
            try
            {
                var result = await Task.Run(
                    () => ReaderNative.Synthesize(chunk, voiceId, lengthScale),
                    token);
                Trace($"synth ok len={chunk.Length} cached={result.Cached} ms={Environment.TickCount64 - started} attempt={attempt}");
                return result;
            }
            catch (NativeException ex) when (ex.Code == "TTS_BUSY" && attempt < 80)
            {
                await Task.Delay(200, token);
            }
            catch (NativeException ex)
            {
                Trace($"synth fail code={ex.Code} ms={Environment.TickCount64 - started}");
                throw;
            }
        }
    }

    public void Stop()
    {
        _synthesisCompleted = false;
        _userPaused = false;
        _trackTimer?.Stop();
        _chunks.Clear();
        _lastReportedSegmentStart = -1;
        try
        {
            _cts?.Cancel();
        }
        catch
        {
            // 忽略取消异常。
        }

        try
        {
            ReaderNative.CancelSynthesize();
        }
        catch
        {
            // 原生取消失败不影响 UI 停止。
        }

        try
        {
            _player.Pause();
            _player.Source = null;
        }
        catch
        {
            // 忽略播放器状态异常。
        }

        if (_list is not null)
        {
            _list.Items.Clear();
            _list = null;
        }
        _cts?.Dispose();
        _cts = null;
    }

    public void Dispose()
    {
        if (_disposed)
        {
            return;
        }
        _disposed = true;
        // 先解绑原生回调，再停播放器，最后释放，避免释放过程中回调访问已销毁对象导致闪退。
        try
        {
            _player.PlaybackSession.PlaybackStateChanged -= OnPlaybackStateChanged;
            _player.MediaEnded -= OnMediaEnded;
            _player.MediaFailed -= OnMediaFailed;
        }
        catch
        {
            // 解绑失败不影响释放流程。
        }
        try
        {
            Stop();
        }
        catch
        {
            // Stop 失败时继续释放。
        }
        _trackTimer?.Stop();
        _trackTimer = null;
        try
        {
            _player.Dispose();
        }
        catch
        {
            // 释放失败忽略，进程即将退出。
        }
    }
}
