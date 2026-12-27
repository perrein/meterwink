"""Starts a Home Assistant for tests, creates its accounts and connects it to its MQTT server.

    python start.py            # needs Docker; can be run again
    docker compose down -v     # removes everything

The accounts are written in the file .env.
"""

import json
import secrets
import subprocess
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

FOLDER = Path(__file__).parent
ACCOUNTS = FOLDER / ".env"
# Not `localhost`: Python first tries it over IPv6, and waits 2 seconds each time.
HOME = "http://127.0.0.1:8123"


def request(path, body=None, token=None, form=False):
    headers = {"Authorization": f"Bearer {token}"} if token else {}
    data = None
    if body is not None:
        data = (urllib.parse.urlencode(body) if form else json.dumps(body)).encode()
        headers["Content-Type"] = "application/x-www-form-urlencoded" if form else "application/json"
    try:
        answer = urllib.request.urlopen(urllib.request.Request(HOME + path, data, headers), timeout=30)
    except urllib.error.HTTPError as error:
        error.msg = f"{path}: {error.read().decode()}"
        raise
    return json.loads(answer.read() or "null")


def accounts():
    """Reads the accounts, made the first time. Compose reads the same file."""
    if not ACCOUNTS.exists():
        made = {"HOME_USER": "test", "HOME_PASSWORD": secrets.token_hex(6),
                "MQTT_USER": "meter", "MQTT_PASSWORD": secrets.token_hex(10)}
        ACCOUNTS.write_text("".join(f"{name}={value}\n" for name, value in made.items()))
    return dict(line.split("=", 1) for line in ACCOUNTS.read_text().splitlines())


def wait():
    print("waiting for Home Assistant", flush=True)
    for _ in range(120):
        try:
            return request("/api/onboarding")
        except urllib.error.HTTPError as error:
            # Once everything is set up, this address no longer exists.
            if error.code == 404:
                return []
        except (OSError, ValueError):
            pass
        time.sleep(2)
    raise SystemExit("Home Assistant does not answer: see `docker compose logs home-assistant`")


def token(code):
    body = {"grant_type": "authorization_code", "code": code, "client_id": HOME + "/"}
    return request("/auth/token", body, form=True)["access_token"]


def sign_in(user, password):
    client = {"client_id": HOME + "/", "redirect_uri": HOME + "/"}
    flow = request("/auth/login_flow", {**client, "handler": ["homeassistant", None]})
    answer = {"client_id": client["client_id"], "username": user, "password": password}
    return token(request(f"/auth/login_flow/{flow['flow_id']}", answer)["result"])


def set_up(user, password, steps):
    """Answers the questions of the first start."""
    left = {step["step"] for step in steps if not step["done"]}
    if "user" in left:
        owner = {"client_id": HOME + "/", "name": "Test", "username": user, "password": password, "language": "fr"}
        access = token(request("/api/onboarding/users", owner)["auth_code"])
    else:
        access = sign_in(user, password)
    for step in ("core_config", "analytics"):
        if step in left:
            request(f"/api/onboarding/{step}", {}, access)
    if "integration" in left:
        request("/api/onboarding/integration", {"client_id": HOME + "/", "redirect_uri": HOME + "/"}, access)
    return access


def connect_mqtt(user, password, access):
    entries = request("/api/config/config_entries/entry", token=access)
    if any(entry["domain"] == "mqtt" for entry in entries):
        return
    flow = request("/api/config/config_entries/flow", {"handler": "mqtt"}, access)
    answer = {"broker": "mqtt", "port": 1883, "username": user, "password": password,
              "other_settings": {"set_client_cert": False, "set_ca_cert": "off"}}
    result = request(f"/api/config/config_entries/flow/{flow['flow_id']}", answer, access)
    if result["type"] != "create_entry":
        raise SystemExit(f"MQTT was not accepted: {result}")


def main():
    made = accounts()
    subprocess.run(["docker", "compose", "up", "-d"], cwd=FOLDER, check=True)
    access = set_up(made["HOME_USER"], made["HOME_PASSWORD"], wait())
    connect_mqtt(made["MQTT_USER"], made["MQTT_PASSWORD"], access)
    print(f"ready: {HOME}, accounts in {ACCOUNTS}")


if __name__ == "__main__":
    main()
