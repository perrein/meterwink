"""Gives the Wi-Fi network to a board connected by USB, instead of using its web page.

Run it with the Python of ESP-IDF, which has all it needs:
    ~/.espressif/python_env/idf5.5_py3.12_env/Scripts/python.exe tools/wifi.py

It replaces the `nvs` partition, which only holds the network and the radio calibration.
"""

import csv
import getpass
import subprocess
import sys
import tempfile
import time
from pathlib import Path

import serial
from serial.tools import list_ports

# As in the smallest of the tables firmware/device/partitions*.csv: the rest is not needed.
OFFSET, SIZE = "0x9000", "0x5000"


def run(*command):
    result = subprocess.run([sys.executable, "-m", *command], capture_output=True, text=True)
    if result.returncode:
        sys.exit(f"{command[0]} failed:\n{result.stdout[-600:]}{result.stderr[-600:]}")


def find_port():
    if len(sys.argv) > 1:
        return sys.argv[1]
    ports = [port.device for port in list_ports.comports() if port.vid]
    if len(ports) != 1:
        sys.exit(f"Give the port of the board, such as COM3. Found: {', '.join(ports) or 'none'}")
    return ports[0]


def follow(port):
    """Restarts the board and waits for its address."""
    board = serial.Serial()
    board.port, board.baudrate, board.timeout = port, 115200, 1
    board.dtr = board.rts = False
    board.open()
    board.rts = True
    time.sleep(0.1)
    board.rts = False
    created = False
    end = time.time() + 100
    while time.time() < end:
        line = board.readline().decode("utf-8", "replace")
        created |= "creating the network" in line
        if "network: network:" in line:
            print("  not joined yet:", line.split("network: network:")[1].strip().removesuffix("\x1b[0m"))
        if "network: address: " in line:
            address = line.split("address: ")[1].split("\x1b")[0].strip()
            if created:
                sys.exit("The board could not join this network. Check the name, the password, "
                         "and that the network works in 2.4 GHz.")
            print(f"\nDone. Open http://{address} or http://meter.local")
            return
    sys.exit("The board did not answer. Press its RST button and try again.")


def main():
    port = find_port()
    name = input("Wi-Fi network: ")
    password = getpass.getpass("Password (not shown while typing): ")
    if not 1 <= len(name.encode()) <= 32 or len(password.encode()) not in (0, *range(8, 64)):
        sys.exit("Wrong length: a password has 8 to 63 characters.")
    with tempfile.TemporaryDirectory() as folder:
        table, image = Path(folder, "nvs.csv"), Path(folder, "nvs.bin")
        with table.open("w", newline="", encoding="utf-8") as file:
            csv.writer(file).writerows([
                ("key", "type", "encoding", "value"),
                ("network", "namespace", "", ""),
                ("name", "data", "string", name),
                ("password", "data", "string", password),
            ])
        run("esp_idf_nvs_partition_gen", "generate", str(table), str(image), SIZE)
        print("Writing to the board...")
        run("esptool", "--port", port, "--baud", "460800", "write_flash", OFFSET, str(image))
    print("Joining the network, up to a minute and a half...")
    follow(port)


if __name__ == "__main__":
    main()
