"""Gathers the licences of all that is in the firmware and in its pages, in `web/public/licences.txt`.

    python tools/licences.py <target folder> <ESP-IDF folder>

Run it after a change of the dependencies, once `firmware/device` is built and `npm ci` done. It stops at a
component that it does not know: look at its licence, then add it below.
"""

import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).parent.parent
OUTPUT = ROOT / "web" / "public" / "licences.txt"
LINE = "-" * 78

# Libraries of ESP-IDF, by the name of their archive. All those under Apache 2.0 are by Espressif, or say so below.
ESPRESSIF = set("""
    app_update bootloader_support btbb core cxx efuse esp-tls esp_app_format esp_coex esp_common esp_driver_gpio
    esp_driver_i2c esp_driver_ledc esp_driver_rmt esp_driver_sdmmc esp_driver_spi esp_driver_tsens esp_driver_uart
    esp_driver_usb_serial_jtag esp_eth esp_event esp_http_client esp_http_server esp_hw_support esp_mm esp_netif
    esp_partition esp_phy esp_pm esp_psram esp_ringbuf esp_rom esp_security esp_system esp_timer esp_vfs_console
    esp_wifi espcoredump espnow espressif__mdns hal log mbedcrypto mbedtls mbedx509 mesh mqtt nvs_flash
    nvs_sec_provider phy pp pthread rtc sdmmc soc spi_flash tcp_transport vfs
""".split())
# The licence of GCC lets programs of any licence contain these.
COMPILER = {"gcc", "stdc++"}
# Archive: name in the list below.
OTHERS = {
    "c_nano": "Newlib", "newlib": "Newlib", "c": "Newlib", "m": "Newlib",
    "espressif__esp32-camera": "esp32-camera", "fatfs": "FatFs", "freertos": "FreeRTOS", "heap": "TLSF",
    "http_parser": "HTTP Parser", "joltwallet__littlefs": "littlefs", "lwip": "lwIP", "net80211": "net80211",
    "wpa_supplicant": "wpa_supplicant", "xt_hal": "Xtensa", "xtensa": "Xtensa",
}
# Parts of Newlib for other processors and systems than these.
OTHER_TARGETS = re.compile(r"targets? only|only .*targets|only \*-linux|i386|i960|iconv|lm32|arm and thumb"
                           r"|microblaze|tic6x|cr16|epiphany|nios2|hppa|spu-", re.I)


def run(*command, folder):
    return subprocess.run(command, cwd=folder, check=True, capture_output=True, text=True, encoding="utf-8").stdout


def read(path):
    return "\n".join(line.rstrip() for line in path.read_text(encoding="utf-8", errors="replace").splitlines()).strip()


def crates():
    """Name, version, licence and folder of the crates that are in the firmware, for both chips."""
    device = ROOT / "firmware" / "device"
    packages = json.loads(run("cargo", "metadata", "--format-version", "1", folder=device))["packages"]
    details = {(p["name"], p["version"]): p for p in packages}
    found = set()
    for chip in ("esp32", "esp32s3"):
        tree = run("cargo", "tree", "-e", "normal,no-proc-macro", "--target", f"xtensa-{chip}-espidf",
                   "--prefix", "none", "--format", "{p}", folder=device)
        found |= {tuple(line.split()[:2]) for line in tree.splitlines() if line.strip()}
    for name, version in sorted(found):
        package = details[name, version.lstrip("v")]
        if package["source"]:
            yield name, package["version"], package["license"], Path(package["manifest_path"]).parent, package["authors"]


def archives(target):
    """The archives of ESP-IDF that the firmware took something from, for both chips."""
    found = set()
    for chip in ("esp32", "esp32s3"):
        maps = sorted((target / f"xtensa-{chip}-espidf/release/build/esp-idf-sys").glob("*/out/build/libespidf.map"),
                      key=lambda path: path.stat().st_mtime)
        if not maps:
            sys.exit(f"build the firmware of the {chip} first")
        text = maps[-1].read_text(encoding="utf-8", errors="replace").split("Linker script and memory map")[1]
        found |= set(re.findall(r"0x[0-9a-f]{8,16}\s+0x[0-9a-f]+\s+\S*?lib([\w.+-]+)\.a\(", text))
    return found, maps[-1].parent.parent / "managed_components"


def newlib(text):
    """Without the parts for other processors and systems."""
    parts = re.split(r"(?m)^(?=\(\d+\) )", text)
    return "\n".join(part for part in parts if not OTHER_TARGETS.search(part.split("\n")[0])).strip()


def copyrights(folder, authors):
    """The lines of the licence files that name the authors."""
    lines = []
    for path in sorted(folder.glob("LICEN*")):
        lines += re.findall(r"(?im)^\s*(copyright (?:\(c\)|©|\d).*)$", read(path))
    lines = [re.sub(r" or$", "", line) for line in lines]
    return lines or [f"Copyright {', '.join(re.sub(r' *<.*?>', '', author) for author in authors)}"]


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    linked, managed = archives(Path(sys.argv[1]))
    components = Path(sys.argv[2]) / "components"
    unknown = linked - ESPRESSIF - COMPILER - set(OTHERS)
    if unknown:
        sys.exit(f"unknown libraries: {', '.join(sorted(unknown))}")
    used = {OTHERS[name] for name in linked if name in OTHERS}

    apache = ["ESP-IDF 5.5, esp32-camera and mdns, by Espressif Systems",
              "Mbed TLS, by Arm Limited (in ESP-IDF)",
              "ESP-MQTT, by Stephen Robinson and Tuan PM (in ESP-IDF)",
              "The Rust standard library, by The Rust Project Developers"]
    mit = ["Copyright (c) 2026 Nicolas Liaudat (digit_recognizer v23, a model of esphome_ai_component, only for the ESP32)",
           "Copyright (c) 2019 jomjol (photos that Wink Needles partly learned from)"]
    zlib = []
    for name, version, licence, folder, authors in crates():
        if "Apache-2.0" in licence:
            apache.append(f"{name} {version}")
        elif "MIT" in licence:
            mit += [f"{line} ({name} {version})" for line in copyrights(folder, authors)]
        elif licence == "Zlib":
            zlib.append(f"{name} {version}")
        else:
            sys.exit(f"{name}: licence {licence}?")
    modules = ROOT / "web" / "node_modules"
    for name in ("preact", "@preact/signals", "@preact/signals-core"):
        mit += [f"{line} ({name})" for line in copyrights(modules / name, [])]
    mit += [f"{line} (Vite)" for line in copyrights(modules / "vite", [])[:1]]
    # Only in the page that installs the firmware.
    apache.append("esptool-js, by Espressif Systems (in the installation page)")
    mit += [f"{line} (pako, in the installation page)" for line in copyrights(modules / "pako", [])[:1]]
    mit.append("Copyright (c) Hugh Kennedy (atob-lite, in the installation page)")
    mit += ["Copyright (c) 2013/2014 Ibrahim Abdelkader (OpenMV, in esp32-camera)",
            "Copyright (c) 2003-2014 Tensilica Inc. (Xtensa headers and libhal, in ESP-IDF)",
            "Copyright (C) Amazon.com, Inc. or its affiliates (FreeRTOS, in ESP-IDF)",
            "Copyright (c) 2020 Brian Pugh (esp_littlefs)"]

    mit_text = read(components / "freertos/FreeRTOS-Kernel/LICENSE.md")
    mit_text = mit_text[mit_text.index("Permission is hereby granted"):]
    wpa = read(components / "wpa_supplicant/README")
    bsd3 = wpa[wpa.index("Redistribution and use"):wpa.index("DAMAGE.") + 7]
    clause = bsd3.index("3. Neither")
    bsd2 = bsd3[:clause] + bsd3[bsd3.index("THIS SOFTWARE"):]
    fatfs = "\n".join(line.lstrip("/ ") for line in read(components / "fatfs/src/ff.h").splitlines()[1:18])
    parser = "\n".join(line.lstrip("/* ") for line in read(components / "http_parser/LICENSE.txt").splitlines())
    own = {
        "Newlib": lambda: newlib(read(components / "newlib/COPYING.NEWLIB")),
        "lwIP": lambda: read(components / "lwip/lwip/COPYING"),
        "wpa_supplicant": lambda: f"Copyright (c) 2002-2022, Jouni Malinen <j@w1.fi> and contributors\n\n{bsd3}",
        "TLSF": lambda: f"Copyright (c) 2006-2016, Matthew Conte\n\n{bsd3}",
        "net80211": lambda: f"Copyright (c) 2004-2008 Sam Leffler, Errno Consulting\n\n{bsd2}",
        "littlefs": lambda: read(managed / "joltwallet__littlefs/src/littlefs/LICENSE.md"),
        "FatFs": lambda: fatfs.strip("-\n "),
        "HTTP Parser": lambda: parser.strip(),
    }

    def section(title, text):
        return f"{LINE}\n{title}\n{LINE}\n\n{text.strip()}\n"

    def listed(names):
        return "\n".join(f"  {name}" for name in dict.fromkeys(names))

    sections = [
        "Licences of MeterWink and of what it contains\n\n"
        "MeterWink and its own models, Wink Digits v1.3 and v1.4 and Wink Needles v1.0, Copyright 2026 Mathieu Perrein,\n"
        "are free for noncommercial use under the PolyForm Noncommercial License 1.0.0,\n"
        "<https://polyformproject.org/licenses/noncommercial/1.0.0>. A commercial use needs a commercial licence, to\n"
        "ask the author for.\n\n"
        "Required Notice: Copyright 2026 Mathieu Perrein (MeterWink)\n\n"
        "MeterWink contains the works below. They keep their own licences, which its licence does not restrict.\n",
        section("Apache License 2.0", f"{listed(apache)}\n\n{read(ROOT / 'models/licences/Apache-2.0.txt')}"),
        section("MIT License", f"{listed(mit)}\n\n{mit_text}"),
        section("Creative Commons Attribution 4.0, <https://creativecommons.org/licenses/by/4.0/legalcode>",
                "Wink Digits partly learned from photos of these sets, cut out and changed:\n\n"
                "  TRODO, a public vehicle odometers dataset, version 1, 2021, by Ali Yürekli, Burcu Yılmazel and\n"
                "  Kaouther Mouheb, <https://doi.org/10.17632/6y8m379mkt.1>\n"
                "  badger model 55 water-meter drum digits dataset, 2026, by Three (S3CUR),\n"
                "  <https://huggingface.co/datasets/S3CUR/badger-55-watermeter>\n\n"
                "And from photos in the public domain (CC0 1.0):\n\n"
                "  A comprehensive dataset for word-wheel water meter reading under challenging conditions, 2026, by\n"
                "  Shunyi Zhao, Yibo Gao, Fei Liu, Yuxuan Zhang and Jonghui Li, <https://doi.org/10.5061/dryad.7d7wm3860>"),
        section("SIL Open Font License 1.1: Saira, the typeface", read(ROOT / "web/src/fonts/OFL.txt")),
        *(section(name, text()) for name, text in own.items() if name in used),
        section("Also", (f"Under the zlib licence:\n{listed(zlib)}\n\n" if zlib else "")
                + "In the public domain: the JPEG encoder of esp32-camera, by Rich Geldreich.\n\n"
                "The character tables of the Rust standard library: Copyright 1991-2024 Unicode, Inc., under the\n"
                "Unicode License V3, <https://www.unicode.org/license.txt>.\n\n"
                "The runtime libraries of GCC, by the Free Software Foundation: GNU GPL 3 with the GCC Runtime\n"
                "Library Exception 3.1, which lets programs under any licence contain them."),
    ]
    missing = used - set(own) - {"esp32-camera", "FreeRTOS", "Xtensa"}
    if missing:
        sys.exit(f"no text for {', '.join(sorted(missing))}")
    OUTPUT.write_text("\n".join(sections), encoding="utf-8", newline="\n")
    print(f"{OUTPUT.name}: {OUTPUT.stat().st_size} bytes, {len(linked)} libraries")


main()
