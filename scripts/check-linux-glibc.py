#!/usr/bin/env python3
"""ELF32/ELF64 Dynamic Library & GLIBC/GLIBCXX/CXXABI Symbol Version Auditor for Legacy Domestic Linux.

Verifies that a built Linux binary (x86_64 or aarch64) has zero GTK / WebKitGTK / OpenSSL
dependencies and requires only GLIBC / GLIBCXX / CXXABI symbol versions compatible with
UOS 20 / Kylin V10 SP1 / Debian 10 (default max: GLIBC_2.28, GLIBCXX_3.4.25, CXXABI_1.3.11).
"""

import argparse
import re
import struct
import sys
from pathlib import Path
from typing import Dict, List, Optional, Tuple

FORBIDDEN_DT_NEEDED = (
    "libwebkit2gtk",
    "libjavascriptcoregtk",
    "libgtk-3",
    "libgtk-4",
    "libayatana-appindicator",
    "libappindicator3",
    "libssl",
    "libcrypto",
)

VERSION_RE = re.compile(r"^(GLIBC|GLIBCXX|CXXABI)_([0-9]+(?:\.[0-9]+)+)$")


def parse_ver_tuple(ver_str: str) -> Tuple[int, ...]:
    return tuple(int(p) for p in ver_str.split("."))


def read_cstr(blob: bytes, offset: int) -> str:
    if offset < 0 or offset >= len(blob):
        return ""
    end = blob.find(b"\x00", offset)
    if end == -1:
        end = len(blob)
    return blob[offset:end].decode("utf-8", errors="replace")


def parse_elf_audit(data: bytes) -> Tuple[int, int, List[str], Dict[str, List[str]]]:
    if len(data) < 64 or data[:4] != b"\x7fELF":
        raise ValueError("Not a valid ELF binary")

    ei_class = data[4]
    ei_data = data[5]
    if ei_data == 1:
        endian = "<"
    elif ei_data == 2:
        endian = ">"
    else:
        raise ValueError(f"Unsupported ELF endianness: {ei_data}")

    if ei_class == 2:
        # ELF64
        e_machine, _e_version, _e_entry, _e_phoff, e_shoff, _e_flags, _e_ehsize, _phent, _phnum, e_shentsize, e_shnum, e_shstrndx = struct.unpack_from(
            f"{endian}HIQQQIHHHHHH", data, 18
        )
        sh_fmt = f"{endian}IIQQQQIIQQ"
        dyn_fmt = f"{endian}qQ"
    elif ei_class == 1:
        # ELF32
        e_machine, _e_version, _e_entry, _e_phoff, e_shoff, _e_flags, _e_ehsize, _phent, _phnum, e_shentsize, e_shnum, e_shstrndx = struct.unpack_from(
            f"{endian}HIIIIIHHHHHH", data, 18
        )
        sh_fmt = f"{endian}IIIIIIIIII"
        dyn_fmt = f"{endian}iI"
    else:
        raise ValueError(f"Unsupported ELF class: {ei_class}")

    sections = []
    for idx in range(e_shnum):
        off = e_shoff + idx * e_shentsize
        if off + struct.calcsize(sh_fmt) > len(data):
            break
        sh_name, sh_type, sh_flags, sh_addr, sh_offset, sh_size, sh_link, sh_info, sh_addralign, sh_entsize = struct.unpack_from(
            sh_fmt, data, off
        )
        sections.append(
            {
                "name_idx": sh_name,
                "type": sh_type,
                "offset": sh_offset,
                "size": sh_size,
                "link": sh_link,
                "info": sh_info,
                "entsize": sh_entsize,
            }
        )

    shstr = b""
    if 0 <= e_shstrndx < len(sections):
        ss = sections[e_shstrndx]
        shstr = data[ss["offset"] : ss["offset"] + ss["size"]]

    for s in sections:
        s["name"] = read_cstr(shstr, s["name_idx"])

    needed: List[str] = []
    verneed_by_lib: Dict[str, List[str]] = {}

    # SHT_DYNAMIC = 6
    dyn_sec: Optional[dict] = next((s for s in sections if s["type"] == 6), None)
    if dyn_sec is not None:
        link = dyn_sec["link"]
        if 0 <= link < len(sections):
            dynstr_sec = sections[link]
            dynstr = data[dynstr_sec["offset"] : dynstr_sec["offset"] + dynstr_sec["size"]]
            step = struct.calcsize(dyn_fmt)
            off = dyn_sec["offset"]
            end = off + dyn_sec["size"]
            while off + step <= end:
                d_tag, d_val = struct.unpack_from(dyn_fmt, data, off)
                off += step
                if d_tag == 0:  # DT_NULL
                    break
                if d_tag == 1:  # DT_NEEDED
                    lib = read_cstr(dynstr, d_val)
                    if lib:
                        needed.append(lib)

    # SHT_GNU_verneed = 0x6ffffffe
    verneed_sec: Optional[dict] = next((s for s in sections if s["type"] == 0x6FFFFFFE), None)
    if verneed_sec is not None:
        link = verneed_sec["link"]
        if 0 <= link < len(sections):
            dynstr_sec = sections[link]
            dynstr = data[dynstr_sec["offset"] : dynstr_sec["offset"] + dynstr_sec["size"]]
            base = verneed_sec["offset"]
            sec_end = base + verneed_sec["size"]
            verneed_fmt = f"{endian}HHIII"  # vn_version, vn_cnt, vn_file, vn_aux, vn_next
            vernaux_fmt = f"{endian}IHHII"  # vna_hash, vna_flags, vna_other, vna_name, vna_next

            cur = base
            while cur + struct.calcsize(verneed_fmt) <= sec_end:
                _vn_version, vn_cnt, vn_file, vn_aux, vn_next = struct.unpack_from(
                    verneed_fmt, data, cur
                )
                lib_name = read_cstr(dynstr, vn_file)
                aux_off = cur + vn_aux
                aux_list: List[str] = verneed_by_lib.setdefault(lib_name, [])
                for _ in range(vn_cnt):
                    if aux_off + struct.calcsize(vernaux_fmt) > sec_end:
                        break
                    _hash, _flags, _other, vna_name, vna_next = struct.unpack_from(
                        vernaux_fmt, data, aux_off
                    )
                    ver_name = read_cstr(dynstr, vna_name)
                    if ver_name and ver_name not in aux_list:
                        aux_list.append(ver_name)
                    if vna_next == 0:
                        break
                    aux_off += vna_next
                if vn_next == 0:
                    break
                cur += vn_next

    return ei_class, e_machine, needed, verneed_by_lib


def audit_elf(
    path: Path, max_glibc: str, max_glibcxx: str, max_cxxabi: str, verbose: bool
) -> Tuple[bool, List[str]]:
    data = path.read_bytes()
    ei_class, e_machine, needed, verneed_by_lib = parse_elf_audit(data)

    max_glibc_t = parse_ver_tuple(max_glibc)
    max_glibcxx_t = parse_ver_tuple(max_glibcxx)
    max_cxxabi_t = parse_ver_tuple(max_cxxabi)

    arch_label = {62: "x86_64", 183: "aarch64", 3: "x86", 40: "arm"}.get(
        e_machine, f"machine({e_machine})"
    )

    if verbose:
        print(f"File       : {path}")
        print(f"ELF        : {32 if ei_class == 1 else 64}-bit {arch_label}")
        print(f"DT_NEEDED  : {', '.join(needed) if needed else '(static)'}")

    failures: List[str] = []

    for lib in needed:
        low = lib.lower()
        for bad in FORBIDDEN_DT_NEEDED:
            if bad in low:
                failures.append(f"Forbidden GUI/WebKitGTK dependency: {lib}")

    max_found_glibc: Optional[Tuple[int, ...]] = None
    max_found_glibcxx: Optional[Tuple[int, ...]] = None
    max_found_cxxabi: Optional[Tuple[int, ...]] = None

    for lib, vers in verneed_by_lib.items():
        if verbose:
            sorted_vers = sorted(
                vers,
                key=lambda s: [int(x) if x.isdigit() else x for x in re.split(r"(\d+)", s)],
            )
            print(f"VERNEED    : {lib} -> {', '.join(sorted_vers)}")
        for v in vers:
            m = VERSION_RE.match(v)
            if not m:
                continue
            prefix, raw_ver = m.group(1), m.group(2)
            vt = parse_ver_tuple(raw_ver)
            if prefix == "GLIBC":
                if max_found_glibc is None or vt > max_found_glibc:
                    max_found_glibc = vt
                if vt > max_glibc_t:
                    failures.append(f"{lib} requires {v} (> max GLIBC_{max_glibc})")
            elif prefix == "GLIBCXX":
                if max_found_glibcxx is None or vt > max_found_glibcxx:
                    max_found_glibcxx = vt
                if vt > max_glibcxx_t:
                    failures.append(f"{lib} requires {v} (> max GLIBCXX_{max_glibcxx})")
            elif prefix == "CXXABI":
                if max_found_cxxabi is None or vt > max_found_cxxabi:
                    max_found_cxxabi = vt
                if vt > max_cxxabi_t:
                    failures.append(f"{lib} requires {v} (> max CXXABI_{max_cxxabi})")

    glibc_str = ".".join(str(x) for x in max_found_glibc) if max_found_glibc else "none"
    glibcxx_str = ".".join(str(x) for x in max_found_glibcxx) if max_found_glibcxx else "none"
    cxxabi_str = ".".join(str(x) for x in max_found_cxxabi) if max_found_cxxabi else "none"
    print(
        f"Summary    : max GLIBC={glibc_str} (limit {max_glibc}), "
        f"max GLIBCXX={glibcxx_str} (limit {max_glibcxx}), "
        f"max CXXABI={cxxabi_str} (limit {max_cxxabi}), "
        f"DT_NEEDED={len(needed)}"
    )

    return len(failures) == 0, failures


def main() -> int:
    ap = argparse.ArgumentParser(
        description="Audit Linux ELF for <= glibc 2.28 / GLIBCXX 3.4.25 / CXXABI 1.3.11 & zero WebKitGTK/OpenSSL"
    )
    ap.add_argument("binary", type=Path, help="Path to ELF executable or shared library")
    ap.add_argument("--max-glibc", default="2.28", help="Max allowed GLIBC_* version (default: 2.28)")
    ap.add_argument("--max-glibcxx", default="3.4.25", help="Max allowed GLIBCXX_* version (default: 3.4.25)")
    ap.add_argument("--max-cxxabi", default="1.3.11", help="Max allowed CXXABI_* version (default: 1.3.11)")
    ap.add_argument("-v", "--verbose", action="store_true", help="Print DT_NEEDED and VERNEED details")
    args = ap.parse_args()

    if not args.binary.is_file():
        print(f"ERROR: Binary not found: {args.binary}", file=sys.stderr)
        return 2

    try:
        ok, failures = audit_elf(args.binary, args.max_glibc, args.max_glibcxx, args.max_cxxabi, args.verbose)
    except Exception as exc:
        print(f"ERROR: Failed to parse ELF {args.binary}: {exc}", file=sys.stderr)
        return 2

    if not ok:
        print("FAIL: Compatibility check failed:", file=sys.stderr)
        for f in failures:
            print(f"  - {f}", file=sys.stderr)
        return 1

    print(
        f"PASS: {args.binary} satisfies <= GLIBC_{args.max_glibc}, <= GLIBCXX_{args.max_glibcxx}, "
        f"<= CXXABI_{args.max_cxxabi}, and zero GTK/WebKitGTK/OpenSSL."
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
