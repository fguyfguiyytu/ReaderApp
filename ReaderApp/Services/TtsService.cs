using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using ReaderApp.Models;
using Windows.Media.Core;
using Windows.Media.Playback;

namespace ReaderApp.Services;

/// <summary>朗读进度对应的文本区间（相对于传给 SpeakAsync 的文本）。</summary>
public sealed class TtsTextPositionEventArgs : EventArgs
{
    public TtsTextPositionEventArgs(int start, int length, double durationSeconds = 0)
    {
        Start = start;
        Length = length;
        DurationSeconds = durationSeconds;
    }

    public int Start { get; }

    public int Length { get; }

    /// <summary>这一句音频的时长（用于逐字跟踪插值）。</summary>
    public double DurationSeconds { get; }
}

/// <summary>
/// 朗读服务：按句合成 WAV，边合成边加入 MediaPlaybackList 播放。
/// 播放到哪一句时通过 TextPositionChanged 通知 UI 做文字高亮跟踪。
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
        _player.MediaEnded += (_, _) =>
        {
            // 边合成边播放时，第一块可能在后续块合成完成前就播完；
            // 只有全部块都已入队后的 MediaEnded 才算真正朗读完成。
            if (_synthesisCompleted)
            {
                PlaybackEnded?.Invoke(this, EventArgs.Empty);
            }
        };
        _player.MediaFailed += (_, args) =>
            PlaybackFailed?.Invoke(this, $"音频播放失败：{args.ErrorMessage}");
    }

    private bool _userPaused;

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

    public void TogglePause()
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
        var list = new MediaPlaybackList();
        _list = list;
        list.CurrentItemChanged += (_, _) =>
        {
            ApplyPlaybackRate();
            var index = (int)list.CurrentItemIndex;
            if (index >= 0 && index < segments.Count)
            {
                var duration = index < _itemDurations.Count ? _itemDurations[index] : 0;
                TextPositionChanged?.Invoke(
                    this,
                    new TtsTextPositionEventArgs(
                        segments[index].Start, segments[index].Length, duration));
            }
        };
        _player.Source = list;
        // 合成本身保持中性语速，倍率交给播放器，切换语速不用重新合成。
        var lengthScale = 1.0;
        SetSpeed(speed);

        try
        {
            var bufferedSeconds = 0.0;
            var playbackStarted = false;
            var completed = 0;
            var batchSize = Math.Max(1, MaxParallelSynthesis);

            // 并行合成：异步请求按批次发出，再按原顺序入队，既提速又不打乱句子顺序。
            for (var start = 0; start < segments.Count; start += batchSize)
            {
                cts.Token.ThrowIfCancellationRequested();
                var batchEnd = Math.Min(start + batchSize, segments.Count);
                var tasks = new List<Task<SynthResultDto>>(batchEnd - start);
                for (var i = start; i < batchEnd; i++)
                {
                    var segment = segments[i];
                    var segmentVoice = segmentVoices is not null
                                       && i < segmentVoices.Count
                                       && !string.IsNullOrWhiteSpace(segmentVoices[i])
                        ? segmentVoices[i]
                        : voiceId;
                    tasks.Add(SynthesizeWithRetryAsync(segment.Text, segmentVoice, lengthScale, cts.Token));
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
                    progress?.Report((completed, segments.Count));

                    // 先攒够一段缓冲再开始播放，避免第一句播完后等下一句合成造成断音。
                    if (!IsFullPreSynthesisRun
                        && !playbackStarted
                        && !_userPaused
                        && (completed == segments.Count || bufferedSeconds >= 12.0))
                    {
                        playbackStarted = true;
                        ApplyPlaybackRate();
                        _player.Play();
                        TextPositionChanged?.Invoke(
                            this,
                            new TtsTextPositionEventArgs(
                                segments[0].Start,
                                segments[0].Length,
                                _itemDurations.Count > 0 ? _itemDurations[0] : 0));
                        PlaybackStarted?.Invoke(this, EventArgs.Empty);
                    }
                    else if (playbackStarted
                             && !_userPaused
                             && _player.PlaybackSession.PlaybackState != MediaPlaybackState.Playing
                             && _player.PlaybackSession.PlaybackState != MediaPlaybackState.Paused)
                    {
                        // 缓冲耗尽（处于 None/Buffering）时重新启动播放；用户暂停时绝不重启。
                        _player.Play();
                    }
                }
            }

            _synthesisCompleted = true;
            if (!playbackStarted && !_userPaused)
            {
                if (list.Items.Count > 0)
                {
                    ApplyPlaybackRate();
                    _player.Play();
                }
                TextPositionChanged?.Invoke(
                    this,
                    new TtsTextPositionEventArgs(
                        segments[0].Start,
                        segments[0].Length,
                        _itemDurations.Count > 0 ? _itemDurations[0] : 0));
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
    private static async Task<SynthResultDto> SynthesizeWithRetryAsync(        string chunk,
        string voiceId,
        double lengthScale,
        CancellationToken token)
    {
        for (var attempt = 0; ; attempt++)
        {
            token.ThrowIfCancellationRequested();
            try
            {
                return await Task.Run(
                    () => ReaderNative.Synthesize(chunk, voiceId, lengthScale),
                    token);
            }
            catch (NativeException ex) when (ex.Code == "TTS_BUSY" && attempt < 80)
            {
                await Task.Delay(200, token);
            }
        }
    }

    public void Stop()
    {
        _synthesisCompleted = false;
        _userPaused = false;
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
        Stop();
        _player.Dispose();
    }
}
