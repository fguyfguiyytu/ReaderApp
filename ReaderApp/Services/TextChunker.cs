using System.Collections.Generic;
using System.Text;

namespace ReaderApp.Services;

/// <summary>文本片段：Start/Length 为在原文本中的字符区间（用于朗读高亮跟踪）。</summary>
public readonly record struct TextSegment(int Start, int Length, string Text);

/// <summary>把整章/整页文本按句子切成带字符区间的片段，供合成与文字跟踪共用。</summary>
public static class TextChunker
{
    public static List<TextSegment> SplitSegments(string text, int maxLength = 160)
    {
        var segments = new List<TextSegment>();
        if (string.IsNullOrEmpty(text))
        {
            return segments;
        }

        var start = 0;
        while (start < text.Length)
        {
            var end = start;
            while (end < text.Length)
            {
                var ch = text[end];
                end++;
                if (end - start >= maxLength)
                {
                    break;
                }
                if (ch is '。' or '！' or '？' or '；' or '…' or '!' or '?' or ';' or '\n'
                    or '”' or '」' or '』')
                {
                    break;
                }
            }

            // 不要把 UTF-16 代理对切成两半。
            if (end < text.Length && end > start && char.IsHighSurrogate(text[end - 1]))
            {
                end--;
            }
            if (end <= start)
            {
                end = start + 1;
            }

            var piece = text.Substring(start, end - start);
            if (!string.IsNullOrWhiteSpace(piece) && HasSpeakableContent(piece))
            {
                segments.Add(new TextSegment(start, piece.Length, piece));
            }
            start = end;
        }
        return segments;
    }

    /// <summary>纯标点/空白/表情片段不应送去合成，否则 TTS 可能把标点名字读出来。</summary>
    private static bool HasSpeakableContent(string text)
    {
        foreach (var ch in text)
        {
            if (char.IsLetterOrDigit(ch))
            {
                return true;
            }
        }
        return false;
    }

    public static List<string> Split(string text, int maxLength = 220)
    {
        var chunks = new List<string>();
        foreach (var segment in SplitSegments(text, maxLength))
        {
            chunks.Add(segment.Text);
        }
        return chunks;
    }
}
