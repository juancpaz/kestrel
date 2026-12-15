import struct
import unittest

import elf2uf2


def image(segments):
    offset = 52 + 32 * len(segments)
    header = struct.pack(
        "<16sHHIIIIIHHHHHH", b"\x7fELF\x01\x01" + bytes(10),
        2, 243, 1, 0, 52, 0, 0, 52, 32, len(segments), 0, 0, 0
    )
    entries = []
    data = b""
    for address, payload in segments:
        entries.append(struct.pack("<IIIIIIII", 1, offset, address, address,
                                   len(payload), len(payload), 5, 4))
        data += payload
        offset += len(payload)
    return header + b"".join(entries) + data


class Uf2Tests(unittest.TestCase):
    def test_flash_pages_and_family(self):
        source = image([(elf2uf2.FLASH_START, b"\xd3\xde\xff\xff"),
                        (elf2uf2.FLASH_START + 300, b"abc")])
        output = elf2uf2.convert(source)
        self.assertEqual(len(output), 1024)
        first = struct.unpack_from("<IIIIIIII", output)
        second = struct.unpack_from("<IIIIIIII", output, 512)
        self.assertEqual(first, (0x0A324655, 0x9E5D5157, 0x2000,
                                 elf2uf2.FLASH_START, 256, 0, 2, elf2uf2.FAMILY))
        self.assertEqual(second[3:7], (elf2uf2.FLASH_START + 256, 256, 1, 2))
        self.assertEqual(output[512 + 32 + 44:512 + 32 + 47], b"abc")
        self.assertEqual(struct.unpack_from("<I", output, 508)[0], 0x0AB16F30)

    def test_rejects_bad_image_and_conflicting_segments(self):
        for source in (
            b"not an elf",
            image([(elf2uf2.FLASH_START, b"bad!")]),
            image([(elf2uf2.FLASH_END, b"\xd3\xde\xff\xff")]),
            image([(elf2uf2.FLASH_START, b"\xd3\xde\xff\xff"),
                   (elf2uf2.FLASH_START, b"\x00")]),
        ):
            with self.subTest(source=source), self.assertRaises(ValueError):
                elf2uf2.convert(source)

    def test_uses_physical_load_address_and_rejects_truncation(self):
        source = bytearray(image([(elf2uf2.FLASH_START, b"\xd3\xde\xff\xff")]))
        struct.pack_into("<I", source, 52 + 8, 0x20000000)
        output = elf2uf2.convert(source)
        self.assertEqual(struct.unpack_from("<I", output, 12)[0], elf2uf2.FLASH_START)
        self.assertEqual(output[32:36], b"\xd3\xde\xff\xff")
        for truncated in (source[:60], source[:-1]):
            with self.subTest(size=len(truncated)), self.assertRaises(ValueError):
                elf2uf2.convert(truncated)


if __name__ == "__main__":
    unittest.main()
