"""Run a CI check without hiding its exit code; expose bounded failure detail.

GitHub annotations remain readable through the API when hosted log downloads
are unavailable. Intended for synthetic test/build output, never secret-bearing
commands. The original stdout/stderr still stream to the workflow log.
"""
import argparse
from collections import deque
import subprocess
import sys


def annotate(title, message):
    def escape(value):
        return value.replace("%", "%25").replace("\r", "%0D").replace("\n", "%0A")
    # Bound by UTF-8 bytes, not characters; leave room for workflow framing.
    tail = message.encode("utf-8")[-28000:].decode("utf-8", errors="replace")
    safe_title = escape(title).replace(",", "%2C").replace(":", "%3A")
    # Hosted annotations may truncate each message around 4 KiB. Split the
    # bounded tail so that the final failure detail is not silently lost.
    data = tail.encode("utf-8")
    chunks = [data[i:i + 2600].decode("utf-8", errors="replace")
              for i in range(0, len(data), 2600)] or [""]
    for index, chunk in enumerate(chunks):
        suffix = f" [{index + 1}/{len(chunks)}]" if len(chunks) > 1 else ""
        print(f"::error title={safe_title}{suffix}::{escape(chunk)}", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--title", required=True)
    parser.add_argument("command", nargs=argparse.REMAINDER)
    args = parser.parse_args()
    command = args.command
    if command and command[0] == "--":
        command = command[1:]
    if not command:
        parser.error("a command is required")
    tail = deque(maxlen=160)
    try:
        process = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                   text=True, encoding="utf-8", errors="replace")
    except OSError as error:
        annotate(args.title, str(error))
        return 127
    for line in process.stdout:
        print(line, end="", flush=True)
        tail.append(line[-28000:])
    process.stdout.close()
    status = process.wait()
    if status:
        annotate(args.title, "".join(tail) or f"Command exited with status {status}")
    return status if status >= 0 else 128 - status


if __name__ == "__main__":
    sys.exit(main())
