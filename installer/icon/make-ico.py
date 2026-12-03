"""Packs square PNG pictures into one Windows .ico file.

usage: python installer/icon/make-ico.py OUT.ico devassist-16.png devassist-24.png ...

Nothing is scaled here: the pictures are drawn for their sizes in Quill (docs/design/devassist-gui.quill, board "App icon", frame
"icon-final"). A file must be a square PNG of the size its name ends in
(devassist-48.png is 48 by 48), at most 256, with 8 bits each of red, green,
blue and alpha and no interlacing. The 256 picture goes in as PNG data; the
smaller ones as uncompressed 32-bit bitmaps, which is what every reader of
.ico files and the resource compiler take. Standard library only.
"""
import re
import struct
import sys
import zlib

PNG_SIGNATURE = b"\x89PNG\r\n\x1a\n"


def picture(path):
    """The size and the bytes of the PNG at `path`, or an error naming what is wrong with it."""
    named = re.search(r"-(\d+)\.png$", path)
    if not named:
        raise SystemExit(f"{path}: the name does not end in -<size>.png")
    with open(path, "rb") as file:
        data = file.read()
    if data[:8] != PNG_SIGNATURE or data[12:16] != b"IHDR":
        raise SystemExit(f"{path}: not a PNG")
    width, height = struct.unpack(">II", data[16:24])
    size = int(named.group(1))
    if (width, height) != (size, size):
        raise SystemExit(f"{path}: is {width} by {height}, its name says {size}")
    if size > 256:
        raise SystemExit(f"{path}: an .ico holds pictures of at most 256")
    return size, data


def pixels(path, size, data):
    """The rows of the PNG `data`, top first, each `size` RGBA pixels as bytes."""
    if data[24:29] != bytes([8, 6, 0, 0, 0]):
        raise SystemExit(f"{path}: must be 8-bit RGBA, not interlaced")
    packed, at = b"", 8
    while at < len(data):
        (length,), kind = struct.unpack(">I", data[at:at + 4]), data[at + 4:at + 8]
        if kind == b"IDAT":
            packed += data[at + 8:at + 8 + length]
        at += 12 + length
    raw, stride, rows, before = zlib.decompress(packed), size * 4, [], bytearray(size * 4)
    for y in range(size):
        kind, line = raw[y * (stride + 1)], bytearray(raw[y * (stride + 1) + 1:(y + 1) * (stride + 1)])
        for x in range(stride):
            left = line[x - 4] if x >= 4 else 0
            up, corner = before[x], (before[x - 4] if x >= 4 else 0)
            if kind == 1:
                line[x] = (line[x] + left) & 255
            elif kind == 2:
                line[x] = (line[x] + up) & 255
            elif kind == 3:
                line[x] = (line[x] + (left + up) // 2) & 255
            elif kind == 4:
                guess = left + up - corner
                near = min((abs(guess - left), 0, left), (abs(guess - up), 1, up), (abs(guess - corner), 2, corner))[2]
                line[x] = (line[x] + near) & 255
            elif kind != 0:
                raise SystemExit(f"{path}: unknown PNG filter {kind}")
        rows.append(bytes(line))
        before = line
    return rows


def bitmap(path, size, data):
    """An .ico's bitmap for a picture: a header, the pixels bottom row first as BGRA, and an empty mask."""
    rows = pixels(path, size, data)
    header = struct.pack("<IiiHHIIiiII", 40, size, size * 2, 1, 32, 0, 0, 0, 0, 0, 0)
    body = b"".join(bytes(row[i + c] for i in range(0, size * 4, 4) for c in (2, 1, 0, 3)) for row in reversed(rows))
    mask = bytes(((size + 31) // 32) * 4) * size
    return header + body + mask


def main(arguments):
    if len(arguments) < 2:
        raise SystemExit(__doc__)
    out, paths = arguments[0], arguments[1:]
    pictures = sorted(picture(path) + (path,) for path in paths)
    if len({size for size, _, _ in pictures}) != len(pictures):
        raise SystemExit("two pictures have the same size")
    # ICONDIR, then one 16-byte ICONDIRENTRY per picture, then the pictures.
    pictures = [(size, data if size == 256 else bitmap(path, size, data)) for size, data, path in pictures]
    header = struct.pack("<HHH", 0, 1, len(pictures))
    offset = len(header) + 16 * len(pictures)
    entries = b""
    for size, data in pictures:
        # A side of 256 is written as 0. One plane, 32 bits a pixel.
        entries += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(data), offset)
        offset += len(data)
    with open(out, "wb") as file:
        file.write(header + entries + b"".join(data for _, data in pictures))
    print(f"{out}: {', '.join(str(size) for size, _ in pictures)}")


if __name__ == "__main__":
    main(sys.argv[1:])
