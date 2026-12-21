#!/usr/bin/env python3
"""Turn a raw capture (capture.py) into a committable fixture.

usage: scrub.py <raw.jsonl> <fixture.jsonl>

Run it from the directory the capture ran in. Replaces that directory with
`/work`, the home directory with `~`, and the user and host names with
placeholders, and keeps only the first three choices of each of the
session's options, such as its models. Antigravity also lists its models
a second time, which is cut the same way, and names the account's plan,
which is replaced.
"""
import getpass, json, os, re, socket, sys

KEPT_CHOICES = 3


def shrink(value):
    if isinstance(value, dict):
        if isinstance(value.get("availableModels"), list):
            value["availableModels"] = value["availableModels"][:KEPT_CHOICES]
        if isinstance(value.get("tier"), dict):
            value["tier"] = {"name": "Plan", "id": "plan"}
        if value.get("type") == "select" and isinstance(value.get("options"), list):
            value["options"] = value["options"][:KEPT_CHOICES]
        for item in value.values():
            shrink(item)
    elif isinstance(value, list):
        for item in value:
            shrink(item)
    return value


def main():
    raw, fixture = sys.argv[1], sys.argv[2]
    work = os.getcwd()
    home = os.path.expanduser("~")
    lines = [json.dumps(shrink(json.loads(line))) for line in open(raw)]
    text = "\n".join(lines) + "\n"
    for path in sorted({work, os.path.realpath(work), work.removeprefix("/private")}, key=len, reverse=True):
        text = text.replace(path, "/work")
    text = text.replace(home, "~")
    text = re.sub(r"[\w.+-]+@[\w-]+(\.[\w-]+)+", "person.example", text)
    for host in {socket.gethostname(), socket.gethostname().split(".")[0] + ".local"}:
        text = text.replace(host, "host.local")
    text = text.replace(getpass.getuser(), "user")
    with open(fixture, "w") as out:
        out.write(text)


main()
