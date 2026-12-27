"""Connects the meter to the test server, and shows what Home Assistant makes of it.

    python check.py 192.168.1.20 192.168.1.10    # the meter, then this computer
"""

import json
import sys
import time
import urllib.request

from start import accounts, request, sign_in


def meter(address, method, path, body=None):
    headers = {"X-Meter": "1", "Content-Type": "application/json"}
    data = None if body is None else json.dumps(body).encode()
    call = urllib.request.Request(f"http://{address}/api/{path}", data, headers, method=method)
    return json.loads(urllib.request.urlopen(call, timeout=30).read())


def main():
    address, computer = sys.argv[1:]
    made = accounts()
    config = meter(address, "GET", "config")
    config["mqtt"].update(enabled=True, server=computer, user=made["MQTT_USER"], password=made["MQTT_PASSWORD"])
    meter(address, "PUT", "config", config)
    for _ in range(20):
        link = meter(address, "GET", "state")["mqtt"]
        if link != "connecting":
            break
        time.sleep(1)
    print("meter:", link)
    time.sleep(3)
    token = sign_in(made["HOME_USER"], made["HOME_PASSWORD"])
    for state in request("/api/states", token=token):
        if "meter" in state["entity_id"]:
            details = state["attributes"]
            print(f"{state['entity_id']:42} {state['state']:28} {details.get('unit_of_measurement', ''):6} "
                  f"{details.get('friendly_name')}")


if __name__ == "__main__":
    main()
