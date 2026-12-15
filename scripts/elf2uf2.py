#!/usr/bin/env python3
"""Convert RP2350 RISC-V ELF flash load segments to UF2."""

import struct
import sys
from pathlib import Path

FLASH_START = 0x10000000
FLASH_END = FLASH_START + 4 * 1024 * 1024
FAMILY = 0xE48BFF5A
PAYLOAD = 256


def convert(elf):
    if len(elf) < 52 or elf[:6] != b"\x7fELF\x01\x01":
        raise ValueError("expected a little-endian ELF32 image")
    header = struct.unpack_from("<16sHHIIIIIHHHHHH", elf)
    if header[2] != 243 or header[9] != 32:
        raise ValueError("expected RISC-V ELF32 program headers")
    phoff, phnum = header[5], header[10]
    if phoff + phnum * 32 > len(elf):
        raise ValueError("truncated program header table")
    pages = {}
    seen = {}
    for index in range(phnum):
        kind, offset, _vaddr, paddr, filesz, memsz, _flags, _align = struct.unpack_from(
            "<IIIIIIII", elf, phoff + index * 32
        )
        if kind != 1 or filesz == 0:
            continue
        if filesz > memsz or offset + filesz > len(elf):
            raise ValueError("invalid load segment")
        if paddr < FLASH_START or paddr + filesz > FLASH_END:
            raise ValueError("load segment outside Pico 2 flash")
        for address, byte in enumerate(elf[offset : offset + filesz], paddr):
            if address in seen and seen[address] != byte:
                raise ValueError("conflicting overlapping segments")
            seen[address] = byte
            page = address & ~(PAYLOAD - 1)
            pages.setdefault(page, bytearray(b"\xff" * PAYLOAD))[address - page] = byte
    if not pages or not any(
        bytes(seen.get(address + i, 0xff) for i in range(4)) == b"\xd3\xde\xff\xff"
        for address in range(FLASH_START, FLASH_START + 4093, 4)
    ):
        raise ValueError("missing IMAGE_DEF marker in first flash sector")
    blocks = []
    for number, (address, data) in enumerate(sorted(pages.items())):
        header = struct.pack(
            "<IIIIIIII", 0x0A324655, 0x9E5D5157, 0x2000, address,
            PAYLOAD, number, len(pages), FAMILY
        )
        blocks.append(header + data + bytes(476 - PAYLOAD) + struct.pack("<I", 0x0AB16F30))
    return b"".join(blocks)


def main():
    if len(sys.argv) != 3:
        raise ValueError("usage: elf2uf2.py input.elf output.uf2")
    output = convert(Path(sys.argv[1]).read_bytes())
    Path(sys.argv[2]).write_bytes(output)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, struct.error) as error:
        print(f"elf2uf2: {error}", file=sys.stderr)
        sys.exit(1)
