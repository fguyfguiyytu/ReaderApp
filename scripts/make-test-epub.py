#!/usr/bin/env python3
"""生成用于开发/验收的中文示例 EPUB：samples/sample.epub。

用法：
    python scripts/make-test-epub.py [输出路径]
"""

import os
import struct
import sys
import zipfile
import zlib


def make_png(width: int, height: int) -> bytes:
    """生成一张蓝紫渐变的封面 PNG（纯标准库，无需 Pillow）。"""
    rows = []
    for y in range(height):
        row = bytearray()
        for x in range(width):
            r = int(28 + (x / width) * 40 + (y / height) * 30)
            g = int(36 + (y / height) * 70)
            b = int(80 + (1 - y / height) * 90)
            if (x // 12 + y // 12) % 2 == 0 and 30 < x < width - 30 and 30 < y < height - 30:
                r, g, b = min(255, r + 10), min(255, g + 10), min(255, b + 16)
            row.extend((r & 0xFF, g & 0xFF, b & 0xFF))
        rows.append(bytes(row))

    def chunk(tag: bytes, data: bytes) -> bytes:
        return (
            struct.pack(">I", len(data))
            + tag
            + data
            + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
        )

    raw = b"".join(b"\x00" + row for row in rows)
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", ihdr)
        + chunk(b"IDAT", zlib.compress(raw, 9))
        + chunk(b"IEND", b"")
    )


CONTAINER = """<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>
"""

OPF = """<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="bookid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:title>拾页示例：星辰彼岸</dc:title>
    <dc:creator>拾页阅读</dc:creator>
    <dc:language>zh-CN</dc:language>
    <dc:identifier id="bookid">urn:uuid:shiye-sample-0001</dc:identifier>
    <meta name="cover" content="cover-image"/>
  </metadata>
  <manifest>
    <item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>
    <item id="chapter1" href="chapter1.xhtml" media-type="application/xhtml+xml"/>
    <item id="chapter2" href="chapter2.xhtml" media-type="application/xhtml+xml"/>
    <item id="chapter3" href="chapter3.xhtml" media-type="application/xhtml+xml"/>
    <item id="cover-image" href="cover.png" media-type="image/png"/>
  </manifest>
  <spine toc="ncx">
    <itemref idref="chapter1"/>
    <itemref idref="chapter2"/>
    <itemref idref="chapter3"/>
  </spine>
</package>
"""

NCX = """<?xml version="1.0" encoding="UTF-8"?>
<ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1">
  <head><meta name="dtb:uid" content="urn:uuid:shiye-sample-0001"/></head>
  <docTitle><text>拾页示例：星辰彼岸</text></docTitle>
  <navMap>
    <navPoint id="n1" playOrder="1"><navLabel><text>第一章 启程</text></navLabel><content src="chapter1.xhtml"/></navPoint>
    <navPoint id="n2" playOrder="2"><navLabel><text>第二章 彼岸</text></navLabel><content src="chapter2.xhtml"/></navPoint>
    <navPoint id="n3" playOrder="3"><navLabel><text>第三章 灯塔</text></navLabel><content src="chapter3.xhtml"/></navPoint>
  </navMap>
</ncx>
"""

CHAPTERS = [
    (
        "第一章 启程",
        [
            "夜色像一层薄薄的墨，覆在城市的屋脊上。林舟推开窗户，冷风灌进来，带着远处河面的湿气。",
            "“你真的要走吗？”母亲站在门口，声音很轻，像是怕惊动了什么。",
            "他没有回头，只把最后一件衬衫叠好，放进那只旧皮箱。箱子的锁扣已经坏了，需要用一根绳子捆住。",
            "“嗯。”他说，“我要去看看海的那一边。”",
            "母亲没有再说话。厨房里传来水壶烧开的响声，像一枚小小的、滚烫的叹息。",
            "天快亮的时候，他提着箱子下楼。楼道里的声控灯一盏一盏亮起来，又一盏一盏熄灭。",
        ],
    ),
    (
        "第二章 彼岸",
        [
            "火车在清晨六点抵达终点站。站台上空无一人，只有一只灰白色的猫蹲在长椅下面。",
            "林舟提着皮箱走出站口，海风迎面扑来，咸涩的味道让他想起小时候吃过的一种腌鱼。",
            "他抬头望向远处，天与海之间有一条很细很亮的线，像是有人在那边点了一盏灯。",
            "小城的街道很窄，两旁的房子都刷着白漆，窗台上摆着不知名的花。墙根处有潮水退去后留下的白痕。",
            "他找了一家临海的旅馆住下。老板娘递给他一把铜钥匙，说：“顶楼那间，晚上能听见浪。”",
        ],
    ),
    (
        "第三章 灯塔",
        [
            "夜里，林舟被一阵低沉的汽笛声惊醒。他披上外套，沿着旅馆后面的石阶走向海堤。",
            "灯塔立在礁石上，一束光缓慢地扫过海面。光掠过的地方，浪尖亮起一小片碎银。",
            "守塔人是个上了年纪的男人，正坐在门口修一盏旧马灯。他抬头看了林舟一眼，往旁边挪了挪，腾出一个位置。",
            "“第一次来？”老人问。",
            "“是。”林舟说。",
            "“那就多坐一会儿。”老人把马灯点亮，“灯要一点一点地修，人也要一点一点地亮起来。”",
            "林舟没有再问。他望着那束旋转的光，忽然觉得自己走了很远的路，终于走到了一个可以停下来的地方。",
        ],
    ),
]


# 给第二章追加足够多的段落，使章节长度超过一屏，便于验证滚动与阅读进度恢复。
_EXTRA = [
    "潮水退去以后，礁石缝里留下一些小小的水洼。水洼里映着天光，像一块块被打碎的镜子。",
    "林舟蹲下来，看见一只寄居蟹拖着一只螺壳慢慢爬过沙地，留下细细的痕迹。",
    "他忽然想起小时候，母亲也带他去过海边。那时他怕水，只敢站在离浪花很远的地方。",
    "如今他已经可以独自站在海边了，可母亲却不在了。想到这里，他的眼睛有些发酸。",
    "老人递给他一杯热茶，茶里放了一小块姜。辛辣的味道从喉咙一直暖到胃里。",
    "“每年冬天，总有几个人来这儿看海。”老人说，“看完了，就走了。也有人留下来。”",
    "“留下来的人做什么？”林舟问。",
    "“修灯，补网，等一艘不知道什么时候会回来的船。”老人笑了笑，“都是些傻事。”",
    "夜深了，海面上的光越来越远。灯塔的光束一圈一圈地转，像一个不知疲倦的钟摆。",
    "林舟把茶杯捧在手里，听老人讲那些船的故事：哪一艘在风暴里失踪，哪一艘又奇迹般地靠岸。",
    "故事讲完的时候，天边已经泛白。老人站起来，伸了个懒腰，说该去给灯添油了。",
    "林舟跟着他爬上塔顶。铁梯很窄，每一级都锈迹斑斑，踩上去发出吱呀的响声。",
    "塔顶的风很大，吹得人站不稳。老人却走得很稳，像脚下生了根。",
    "“你看。”老人指着远处。海平面上浮起一条金红色的线，太阳正在慢慢升起。",
    "林舟眯起眼睛。那一刻，他觉得心里有什么东西被照亮了，很轻，很暖。",
    "“谢谢。”他说。老人摆了摆手，转身去检查灯芯，背影被晨光拉得很长。",
    "下塔的时候，林舟在最后一级台阶上停了停。他回头望了一眼那盏灯，然后推开门，走了出去。",
    "街上已经有早起的摊贩在支棚子，蒸笼里冒出白色的热气。小城醒过来了。",
    "他沿着来时的路往回走。海风依旧咸涩，街角的猫仍旧蹲在长椅下面，好像什么都没有发生过。",
    "但林舟知道，有些东西已经不一样了。他不再急着赶路，也不再害怕停下来。",
]
CHAPTERS[1] = (CHAPTERS[1][0], CHAPTERS[1][1] + _EXTRA)


def chapter_xhtml(title: str, paragraphs: list[str]) -> str:
    body = "\n".join(f"<p>{p}</p>" for p in paragraphs)
    return f"""<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml">
<head><title>{title}</title></head>
<body>
<h1>{title}</h1>
{body}
</body>
</html>
"""


def build(output: str) -> None:
    os.makedirs(os.path.dirname(os.path.abspath(output)), exist_ok=True)
    with zipfile.ZipFile(output, "w") as archive:
        archive.writestr(
            "mimetype", "application/epub+zip", compress_type=zipfile.ZIP_STORED
        )
        archive.writestr(
            "META-INF/container.xml", CONTAINER, compress_type=zipfile.ZIP_DEFLATED
        )
        archive.writestr("OEBPS/content.opf", OPF, compress_type=zipfile.ZIP_DEFLATED)
        archive.writestr("OEBPS/toc.ncx", NCX, compress_type=zipfile.ZIP_DEFLATED)
        for index, (title, paragraphs) in enumerate(CHAPTERS, start=1):
            archive.writestr(
                f"OEBPS/chapter{index}.xhtml",
                chapter_xhtml(title, paragraphs),
                compress_type=zipfile.ZIP_DEFLATED,
            )
        archive.writestr(
            "OEBPS/cover.png", make_png(300, 420), compress_type=zipfile.ZIP_DEFLATED
        )
    print(f"已生成示例书：{os.path.abspath(output)}")


if __name__ == "__main__":
    target = sys.argv[1] if len(sys.argv) > 1 else os.path.join(
        os.path.dirname(os.path.dirname(os.path.abspath(__file__))),
        "samples",
        "sample.epub",
    )
    build(target)
