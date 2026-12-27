#!/usr/bin/env python3
"""Refuses an exe that would crash as soon as it starts on Windows.

Windows loads a program at a random address and corrects the addresses listed in its
relocation table. Some versions of the mingw-w64 linker also list offsets into
thread-local storage there. "Correcting" those breaks them. They are 32 bits wide, and a
64-bit program has no other reason to list a 32-bit value.

    scripts/check-exe.py target/x86_64-pc-windows-gnu/release/skewplay.exe
"""
import struct
import sys

HIGHLOW = 3  # a 32-bit address


def relocations(exe):
    pe = struct.unpack_from("<I", exe, 0x3C)[0]
    sections, header_size = struct.unpack_from("<H", exe, pe + 6)[0], struct.unpack_from("<H", exe, pe + 20)[0]
    header = pe + 24
    if struct.unpack_from("<H", exe, header)[0] != 0x20B:
        sys.exit("not a 64-bit exe")
    start, size = struct.unpack_from("<II", exe, header + 112 + 5 * 8)
    for i in range(sections):
        _, length, address, _, at = struct.unpack_from("<8sIIII", exe, header + header_size + 40 * i)
        if address <= start < address + length:
            block = at + start - address
            break
    else:
        sys.exit("no relocation table, so Windows cannot load it at a random address")
    end = block + size
    while block + 8 <= end:
        page, length = struct.unpack_from("<II", exe, block)
        if length < 8:
            break
        for (entry,) in struct.iter_unpack("<H", exe[block + 8 : block + length]):
            yield page + (entry & 0xFFF), entry >> 12
        block += length


bad = [address for address, kind in relocations(open(sys.argv[1], "rb").read()) if kind == HIGHLOW]
if bad:
    sys.exit(f"{sys.argv[1]} would crash on Windows: {len(bad)} wrong relocations, the first at 0x{bad[0]:x}. See rust-toolchain.toml.")
print(f"{sys.argv[1]}: relocations are fine")
