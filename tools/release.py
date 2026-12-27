"""Makes the files of a release from what `cargo build --release` made in `firmware/device`.

    python tools/release.py <version> <target folder> <output folder>

For each chip that was built:
    <chip>-firmware.bin              what the devices download, and what can be chosen in their Device page
    <chip>-<size>mb-bootloader.bin   } also needed by a board that never had this firmware, by size of its flash
    <chip>-<size>mb-partitions.bin   }
`release.json`, which tells the devices the version and the signature of each firmware, and the installation
page where each file goes, and `licences.txt`, the licences of what the firmware contains, which must go with it.

Each firmware is signed: a device only installs by itself one that has the signature of its project. The private
key is given in `METER_SIGNING_KEY`, as text, or its file in `METER_SIGNING_KEY_FILE`. It is never in the
project: only the public one is, in `firmware/app/src/signing-key.der`. A project of its own makes its pair once:

    openssl ecparam -name prime256v1 -genkey -noout -out signing-key.pem
    openssl ec -in signing-key.pem -pubout -outform DER -out firmware/app/src/signing-key.der
"""

import hashlib
import json
import os
import re
import shutil
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

DEVICE = Path(__file__).parent.parent / "firmware" / "device"
LICENCES = Path(__file__).parent.parent / "web" / "public" / "licences.txt"
PUBLIC_KEY = Path(__file__).parent.parent / "firmware" / "app" / "src" / "signing-key.der"
# Chip: place of the bootloader, partitions by size of the flash in MB.
CHIPS = {
    "esp32": (0x1000, {4: "partitions.csv"}),
    "esp32s3": (0, {8: "partitions_8mb.csv", 16: "partitions_16mb.csv"}),
}
PARTITIONS = 0x8000


def espflash(*arguments):
    subprocess.run(["espflash", *map(str, arguments)], check=True, stdout=subprocess.DEVNULL)


def places(table):
    """Offset and size of each partition, by name, from the binary table."""
    found = {}
    for start in range(0, len(table), 32):
        magic, _, _, offset, size, name = struct.unpack_from("<HBBII16s", table, start)
        if magic == 0x50AA:
            found[name.rstrip(b"\0").decode()] = (offset, size)
    return found


def bootloader(content, flash):
    """The same for another size of the flash, in MB: only its header tells it."""
    code = {4: 2, 8: 3, 16: 4}[flash]
    # The last bytes are the hash of the others.
    changed = content[:3] + bytes([code << 4 | content[3] & 0x0F]) + content[4:-32]
    if hashlib.sha256(content[:-32]).digest() != content[-32:]:
        sys.exit("bootloader.bin: not as expected")
    return changed + hashlib.sha256(changed).digest()


def package(chip, target, output):
    """What a board needs for each size of its flash, from the smallest."""
    bootloader_at, tables = CHIPS[chip]
    built = target / f"xtensa-{chip}-espidf" / "release"
    firmware = f"{chip}-firmware.bin"
    # The size in this header counts for nothing: the one of the bootloader does.
    espflash("save-image", "--chip", chip, "--flash-size", f"{max(tables)}mb", built / "meter-device",
             output / firmware)
    size = (output / firmware).stat().st_size
    layouts = []
    for flash, table in tables.items():
        names = {part: f"{chip}-{flash}mb-{part}.bin" for part in ("bootloader", "partitions")}
        # The one of ESP-IDF, and not the one of espflash: it goes back to the old firmware when a new one fails.
        content = bootloader((built / "bootloader.bin").read_bytes(), flash)
        (output / names["bootloader"]).write_bytes(content)
        espflash("partition-table", "--to-binary", "-o", output / names["partitions"], DEVICE / table)
        where = places((output / names["partitions"]).read_bytes())
        if max(at + length for at, length in where.values()) > flash << 20:
            sys.exit(f"{table}: larger than {flash} MB")
        at, room = where["ota_0"]
        if size > room:
            sys.exit(f"{chip}: {size} bytes, but there is only room for {room}")
        print(f"{chip}, {flash} MB: {size} bytes, {room - size} left")
        layouts.append({
            "flash": flash,
            "parts": [
                {"file": names["bootloader"], "at": bootloader_at},
                {"file": names["partitions"], "at": PARTITIONS},
                {"file": firmware, "at": at},
            ],
            # Tells which of the two firmwares starts. Empty, it is the first.
            "clear": where["otadata"],
        })
    return layouts


def openssl(*arguments):
    return subprocess.run(["openssl", *map(str, arguments)], capture_output=True)


def signature(firmware, key):
    """Of the file, in hexadecimal: ECDSA on P-256 over its SHA-256, as openssl writes it."""
    with tempfile.TemporaryDirectory() as folder:
        signed = Path(folder) / "signature"
        if openssl("dgst", "-sha256", "-sign", key, "-out", signed, firmware).returncode:
            sys.exit("the private key could not sign: is it a P-256 key, as the docstring makes it?")
        # With the key that the devices have: another private key would make firmwares that none installs.
        check = openssl("dgst", "-sha256", "-verify", PUBLIC_KEY, "-keyform", "DER", "-signature", signed,
                        firmware)
        if check.returncode:
            sys.exit(f"the private key does not go with {PUBLIC_KEY.name}, the public key of the firmware")
        return signed.read_bytes().hex()


def private_key(folder):
    """The file of the private key. Given as text, it is written where only this run reads it."""
    if file := os.environ.get("METER_SIGNING_KEY_FILE"):
        return Path(file)
    text = os.environ.get("METER_SIGNING_KEY", "").strip()
    if not text:
        sys.exit("no private key: give METER_SIGNING_KEY or METER_SIGNING_KEY_FILE, as the docstring says")
    key = Path(folder) / "key.pem"
    key.touch(mode=0o600)
    key.write_text(text + "\n", encoding="ascii")
    return key


def main():
    if len(sys.argv) != 4 or not re.fullmatch(r"\d+\.\d+\.\d+", sys.argv[1]):
        sys.exit(__doc__)
    version, target, output = sys.argv[1], Path(sys.argv[2]), Path(sys.argv[3])
    output.mkdir(parents=True, exist_ok=True)
    built = [chip for chip in CHIPS if (target / f"xtensa-{chip}-espidf/release/meter-device").exists()]
    if not built:
        sys.exit(f"nothing built in {target}")
    boards = {chip: package(chip, target, output) for chip in built}
    with tempfile.TemporaryDirectory() as folder:
        key = private_key(folder)
        signatures = {chip: signature(output / f"{chip}-firmware.bin", key) for chip in built}
    release = json.dumps({"version": version, "boards": boards, "signatures": signatures}, indent=2)
    (output / "release.json").write_text(release + "\n", encoding="utf-8")
    shutil.copy(LICENCES, output)


main()
