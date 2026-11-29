#!/usr/bin/env python3
"""把一张方形 PNG 转成多尺寸 Windows .ico（去掉圆角外的白底，保留透明背景）。

用法：
    python scripts/make-app-icon.py <source.png> <out.ico>
"""

import os
import sys

from PIL import Image, ImageDraw


def build_icon(source: str, output: str) -> None:
    image = Image.open(source).convert("RGBA")
    width, height = image.size

    # 从四角泛洪，把圆角外的白色背景变成透明；内部米色纸面不会被误伤。
    for point in ((0, 0), (width - 1, 0), (0, height - 1), (width - 1, height - 1)):
        try:
            ImageDraw.floodfill(image, point, (0, 0, 0, 0), thresh=28)
        except Exception:
            pass

    alpha = image.getchannel("A")
    bbox = alpha.getbbox()
    if bbox:
        image = image.crop(bbox)

    side = max(image.size)
    padding = max(2, int(side * 0.03))
    canvas = Image.new("RGBA", (side + padding * 2, side + padding * 2), (0, 0, 0, 0))
    canvas.paste(
        image,
        ((canvas.width - image.width) // 2, (canvas.height - image.height) // 2),
        image,
    )
    canvas = canvas.resize((256, 256), Image.Resampling.LANCZOS)

    os.makedirs(os.path.dirname(os.path.abspath(output)), exist_ok=True)
    canvas.save(
        output,
        format="ICO",
        sizes=[(16, 16), (20, 20), (24, 24), (32, 32), (40, 40), (48, 48), (64, 64), (128, 128), (256, 256)],
    )
    preview = os.path.splitext(output)[0] + "-preview.png"
    canvas.save(preview, format="PNG")
    print(f"icon -> {output}")
    print(f"preview -> {preview}")


if __name__ == "__main__":
    if len(sys.argv) != 3:
        print(__doc__)
        sys.exit(1)
    build_icon(sys.argv[1], sys.argv[2])
