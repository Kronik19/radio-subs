import struct
import unittest

from generar_huellas import fingerprints, fnv, key


class Fingerprints(unittest.TestCase):
    def test_hash_matches_fnv1a64(self):
        self.assertEqual(fnv(b'hello'), 0xa430d84680aabd0b)

    def test_first_pair_and_fixed_later_pair_without_prefix(self):
        packets = [bytes((0x48, i)) for i in range(16)]
        raw = b''.join(struct.pack('<H', len(p)) + p for p in packets).ljust(2048, b'\0')
        self.assertEqual(fingerprints(raw), [fnv(packets[i]) for i in (0, 1, 12, 13)])

    def test_short_clip_and_truncated_packet(self):
        self.assertEqual(fingerprints(b'\x01\x00\x48\x01\x00\xf8'), [fnv(b'\x48'), fnv(b'\xf8')])
        with self.assertRaises(ValueError):
            fingerprints(b'\x04\x00\x48')

    def test_compact_key(self):
        self.assertEqual(key(1, 2, 3), (1 << 21) | (2 << 2) | 3)


if __name__ == '__main__':
    unittest.main()
