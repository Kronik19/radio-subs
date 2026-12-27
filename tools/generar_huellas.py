"""Build the development XApu police fingerprint index (see docs/policia-diag.md)."""

import argparse
import json
import mmap
import struct
from pathlib import Path

MAGIC = b'RSPOL001'
HEADER = struct.Struct('<8sIIII')
ROW = struct.Struct('<QI')
U16 = struct.Struct('<H')
U32 = struct.Struct('<I')
MASK = (1 << 64) - 1
STUDY = Path(__file__).resolve().parent


def fnv(payload):
    h = 0xcbf29ce484222325
    for b in payload:
        h = ((h ^ b) * 0x100000001b3) & MASK
    return h


def key(bank, ordinal, slot):
    if not (0 <= bank < 2048 and 0 <= ordinal < (1 << 19) and 0 <= slot < 4):
        raise ValueError(f'fingerprint key out of range: {bank}/{ordinal}/{slot}')
    return (bank << 21) | (ordinal << 2) | slot


def fingerprints(raw, start=0, size=None):
    """Take zero-based packets 0/1 and, if present, 12/13; skip AWC block padding."""
    end = start + size if size is not None else len(raw)
    selected = []
    packet = 0
    for block in range(start, end, 2048):
        pos, stop = block, min(block + 2048, end)
        while pos + 2 <= stop:
            n, = U16.unpack_from(raw, pos)
            if n == 0 and not any(raw[pos:stop]):
                break
            if not (1 <= n <= 1275 and pos + 2 + n <= stop):
                raise ValueError(f'bad packet length {n} at {pos:#x}')
            if packet in (0, 1, 12, 13):
                selected.append(fnv(raw[pos+2:pos+2+n]))
            if packet == 13:
                return selected
            packet += 1
            pos += 2 + n
        if pos + 2 > stop and any(raw[pos:stop]):
            raise ValueError(f'nonzero block tail at {pos:#x}')
    return selected[:2]  # Never write an incomplete later pair.


def replace_bytes(path, data):
    tmp = path.with_suffix(path.suffix + '.tmp')
    tmp.write_bytes(data)
    tmp.replace(path)


def run(study, rpf):
    groups = json.loads((study/'cruce.json').read_text(encoding='utf-8'))
    evidence = json.loads((study/'evidencia.json').read_text(encoding='utf-8'))
    offsets = {off for group in groups.values() for off in group}
    expected_banks = sum(row['awc'] for row in evidence['totals'].values())
    expected_clips = sum(row['clips'] for row in evidence['totals'].values())
    if len(offsets) != sum(map(len, groups.values())) or len(offsets) != expected_banks:
        raise ValueError('positive bank list and study disagree')
    banks = sorted(b for b in json.loads((study/'censo.json').read_text(encoding='utf-8')) if b[0] in offsets)
    if {b[0] for b in banks} != offsets or len(banks) != len(offsets):
        raise ValueError('bank missing or repeated in census')
    sample = {}
    for tag, row in evidence['matched_sample'].items():
        offset, ordinal = tag.split(':')
        if row['text']:
            sample.setdefault(int(offset, 16), {})[int(ordinal)] = row

    rows, bank_table, texts = [], bytearray(), []
    clips = anchors = 0
    with rpf.open('rb') as f, mmap.mmap(f.fileno(), 0, access=mmap.ACCESS_READ) as raw:
        for bank, (off, flag, count, _, _, _, entries) in enumerate(banks):
            if flag != 0xff02 or len(entries) != count or raw[off:off+6] != b'ADAT\x01\x00' or U16.unpack_from(raw, off+6)[0] != flag or U32.unpack_from(raw, off+8)[0] != count:
                raise ValueError(f'AWC header disagrees with census at {off:#x}')
            if any(row[0] != i for i, row in enumerate(entries)):
                raise ValueError(f'invalid ordinal in census at {off:#x}')
            bank_table.extend(ROW.pack(off, count))
            if off in sample:
                ids = [w & 0x1fffffff for (w,) in U32.iter_unpack(raw[off+16:off+16+4*count])]
                for ordinal, row in sorted(sample[off].items()):
                    asset_id = int(row['id'].rsplit('-', 1)[1], 16)
                    if ids[ordinal] == asset_id and ids.count(asset_id) == 1:
                        text = ' '.join(row['text'].split())
                        texts.append(f'{off:#x}\t{ordinal}\t{text}\n')
            # Physical order keeps accesses sequential; the stored key retains canonical ordinal.
            for ordinal, rel, size, codec, channels, *_ in sorted(entries, key=lambda row: row[1]):
                if (codec, channels) != (11, 1) or size <= 0 or off + rel + size > len(raw):
                    raise ValueError(f'expected in-bounds mono Opus: {off:#x}/{ordinal}')
                try:
                    hashes = fingerprints(raw, off + rel, size)
                except ValueError as exc:
                    raise ValueError(f'{off:#x}/{ordinal}: {exc}') from exc
                if len(hashes) < 2:
                    raise ValueError(f'{off:#x}/{ordinal}: fewer than two packets')
                for slot, h in enumerate(hashes):
                    rows.append((h << 32) | key(bank, ordinal, slot))
                clips += 1
                anchors += len(hashes) == 4
            if (bank + 1) % 100 == 0:
                print(f'{bank+1}/{len(banks)} banks, {clips} clips', flush=True)
    if clips != expected_clips or len(rows) != 2 * (clips + anchors):
        raise ValueError('coverage disagrees with study or row counts')
    rows.sort()
    dst = study/'policia-huellas.bin'
    tmp = dst.with_suffix('.bin.tmp')
    with tmp.open('wb') as out:
        out.write(HEADER.pack(MAGIC, len(banks), clips, len(rows), 0))
        out.write(bank_table)
        buf = bytearray(ROW.size * 16384)
        used = 0
        for row in rows:
            ROW.pack_into(buf, used, row >> 32, row & 0xffffffff)
            used += ROW.size
            if used == len(buf):
                out.write(buf)
                used = 0
        out.write(memoryview(buf)[:used])
    tmp.replace(dst)
    replace_bytes(study/'policia-textos.tsv', ''.join(texts).encode('utf-8'))
    print(json.dumps(dict(banks=len(banks), clips=clips, with_anchors=anchors, fingerprints=len(rows), bytes=dst.stat().st_size, texts=len(texts))), flush=True)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--study', type=Path, default=STUDY)
    parser.add_argument('--rpf', type=Path, help='audio.rpf (default: <study>/audio.rpf)')
    args = parser.parse_args()
    run(args.study, args.rpf or args.study / 'audio.rpf')
