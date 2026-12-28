"""Reads a .Civ6Save: the plain parts with their strings, and the packed parts.

Layout: `CIV6`, a list of fields that is not packed (the header), the packed game, then a short part that is not packed. A single player save has another
packed part in its header. A packed part is a zlib stream in pieces of 64 KiB, each with its length in 4 bytes before it. The stream ends with a sync
flush: no end mark, no checksum.
"""
import re
import struct
import sys
import zlib

PIECE = 0x10000
START = b"\x00\x00\x01\x00\x78\x9c"  # Length of the first full piece, then the start of a zlib stream.
ZLIB = re.compile(rb"\x78(?=[\x01\x5e\x9c\xda])")
STRING = re.compile(rb"(?s)(.{4})\x05\x00\x00\x00(.{3})[\x20\x21]\x01\x00\x00\x00")  # Tag, type 5, length with the final 0.

MOD_ID = bytes.fromhex("545fc404")
MOD_TITLE = bytes.fromhex("72e13430")
WORKSHOP_ID = bytes.fromhex("92f5b06d")
GAME_SPEED = bytes.fromhex("99b0d905")
MAP_SIZE = bytes.fromhex("405c830b")
GAME_VERSION = bytes.fromhex("da45053a")
LEADER = bytes.fromhex("a1b2b76b")
PLAYER_NAME = bytes.fromhex("fd6bb9da")
PLAYER_ACCOUNT = bytes.fromhex("9a24728e")  # name@account
GAME_NAME = bytes.fromhex("3edccacf")  # <name>'s Game, unless the host typed another one


class Damaged(ValueError):
    pass


def unpack(data, at):
    """(end, unpacked) of the packed part that begins at `at`."""
    pieces = []
    while True:
        if at + 4 > len(data):
            raise Damaged("the file ends inside a packed part")
        size, = struct.unpack_from("<I", data, at)
        if size > PIECE or at + 4 + size > len(data):
            raise Damaged(f"a packed part breaks off at byte {at} of {len(data)}")
        pieces.append(data[at + 4:at + 4 + size])
        at += 4 + size
        if size < PIECE:  # Only the last piece is shorter.
            break
    unpacker = zlib.decompressobj()
    try:
        unpacked = unpacker.decompress(b"".join(pieces))
    except zlib.error as e:
        raise Damaged(f"a packed part cannot be unpacked: {e}") from None
    if unpacker.unused_data:
        raise Damaged(f"{len(unpacker.unused_data)} unknown bytes follow the end of a packed part")
    return at, unpacked


class Save:
    """`parts`: (as in the file, unpacked) of each part in order. Unpacked is None for a plain part. Plain and packed take turns, the first is plain."""

    def __init__(self, data):
        if data[:4] != b"CIV6":
            raise Damaged("not a save of Civilization VI (it does not start with CIV6)")
        self.data, self.parts, at = data, [], 0
        while (start := data.find(START, at)) >= 0:
            end, unpacked = unpack(data, start)
            self.parts += [(data[at:start], None), (data[start:end], unpacked)]
            at = end
        self.parts.append((data[at:], None))
        if len(self.parts) == 1:
            raise Damaged("the packed game is missing")

    def strings(self):
        """(tag, value without the final 0) of each string in the plain parts."""
        for raw, unpacked in self.parts:
            if unpacked is None:
                yield from ((tag, value) for tag, _, value in strings(raw))

    def hidden(self):
        """Where in the plain parts more could be unpacked, whatever its pieces: nobody would search it for names."""
        found, at = [], 0
        for raw, unpacked in self.parts:
            if unpacked is None:
                for m in ZLIB.finditer(raw):
                    try:
                        if len(zlib.decompressobj().decompress(raw[m.start():m.start() + PIECE])) >= 16:
                            found.append(at + m.start())
                    except zlib.error:
                        pass  # Two bytes that only look like a start.
            at += len(raw)
        return found

    def values(self, tag):
        """The strings with this tag, each once."""
        return list(dict.fromkeys(value.decode(errors="replace") for t, value in self.strings() if t == tag and value))


def strings(raw):
    """(tag, position, value without the final 0) of each string of a plain part."""
    at = 0
    while m := STRING.search(raw, at):
        size = int.from_bytes(m[2], "little")
        if size and m.end() + size <= len(raw):
            yield m[1], m.end(), raw[m.end():m.end() + size].rstrip(b"\0")
            at = m.end() + size
        else:
            at = m.start() + 1


def pack(data):
    """The packed part as the game writes it: level 6, a sync flush, pieces of 64 KiB."""
    for level in (6, 5):  # Another level if the last piece is a full one: how the game marks the end then is not known.
        packer = zlib.compressobj(level)
        stream = packer.compress(data) + packer.flush(zlib.Z_SYNC_FLUSH)
        if len(stream) % PIECE:
            break
    pieces = (stream[at:at + PIECE] for at in range(0, len(stream), PIECE))
    return b"".join(struct.pack("<I", len(p)) + p for p in pieces)


def read(path):
    with open(path, "rb") as f:
        return Save(f.read())


def plain_output():
    """A Windows console may not know every letter of a name: `?` instead of an error."""
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(errors="replace")
