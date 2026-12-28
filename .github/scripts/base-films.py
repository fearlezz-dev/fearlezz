"""Takes the films of a leg's checks out of the proof a run of the base branch kept.

The proof is one zip on GitHub, most of it stills. This asks GitHub's storage for only the bytes
of `proof.json` and those films, so nothing is uploaded again and nothing else is downloaded.
The token goes to GitHub's API alone, never to the storage the API sends us on to, and the
storage's address, which opens the zip to anyone, is never printed.

`proof.json` is written last: without it Fearlezz compares nothing and a person looks, so any
failure here only means that.

Usage: base-films.py <run id> <checks, space separated> <folder>
"""

import io
import json
import os
import re
import shutil
import signal
import sys
import urllib.error
import urllib.request
import zipfile

SECONDS = 120
# Where a zip says where its list of files is; a list longer than this is one request more.
TAIL = 66 * 1024


class Stop(Exception):
    """Why there are no films, in words that are safe to print."""


class Stay(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args):
        return None


class Remote(io.RawIOBase):
    """The zip, read by exact ranges. A server that would send all of it is not read at all."""

    def __init__(self, url):
        self.url, self.at, self.taken = url, 0, 0
        self.start, self.held = 0, b""
        self.size = 1
        self.hold(0, 1)

    def hold(self, start, end):
        end = min(end, self.size)
        ask = urllib.request.Request(self.url, headers={"Range": f"bytes={start}-{end - 1}"})
        with urllib.request.urlopen(ask, timeout=30) as answer:
            said = re.fullmatch(r"bytes (\d+)-(\d+)/(\d+)", answer.headers.get("Content-Range", ""))
            if answer.status != 206 or not said or int(said[1]) != start or int(said[2]) != end - 1:
                raise Stop("GitHub's storage does not send parts of a proof")
            self.size = int(said[3])
            self.held = answer.read(end - start)
        self.start = start
        self.taken += len(self.held)
        if len(self.held) != end - start:
            raise Stop("GitHub's storage sent less than asked")

    def readable(self):
        return True

    def seekable(self):
        return True

    def tell(self):
        return self.at

    def seek(self, to, whence=io.SEEK_SET):
        self.at = to + {io.SEEK_SET: 0, io.SEEK_CUR: self.at, io.SEEK_END: self.size}[whence]
        return self.at

    def readinto(self, into):
        end = min(self.at + len(into), self.size)
        if end <= self.at:
            return 0
        if self.at < self.start or end > self.start + len(self.held):
            self.hold(self.at, end)
        some = self.held[self.at - self.start : end - self.start]
        into[: len(some)] = some
        self.at = end
        return len(some)


def storage(run):
    """The address GitHub's storage has the proof of `run` at."""
    api = os.environ.get("GITHUB_API_URL", "https://api.github.com")
    repository = os.environ["GITHUB_REPOSITORY"]
    headers = {
        "Authorization": f"Bearer {os.environ['GH_TOKEN']}",
        "Accept": "application/vnd.github+json",
        "User-Agent": "fearlezz-action",
    }
    opener = urllib.request.build_opener(Stay)

    def ask(path):
        return opener.open(urllib.request.Request(f"{api}/repos/{repository}/actions/{path}", headers=headers), timeout=30)

    with ask(f"runs/{run}/artifacts?name=fearlezz-proof") as answer:
        kept = [a for a in json.load(answer)["artifacts"] if a["name"] == "fearlezz-proof" and not a["expired"]]
    if len(kept) != 1:
        raise Stop("that run keeps no proof")
    try:
        ask(f"artifacts/{int(kept[0]['id'])}/zip").close()
    except urllib.error.HTTPError as moved:
        if moved.code in (302, 307) and moved.headers.get("Location"):
            return moved.headers["Location"]
        raise
    raise Stop("GitHub does not say where that proof is")


def take(run, checks, into):
    remote = Remote(storage(run))
    remote.hold(max(0, remote.size - TAIL), remote.size)
    with zipfile.ZipFile(remote) as proof:
        starts = sorted([e.header_offset for e in proof.infolist()] + [proof.start_dir])

        def read(name):
            entry = proof.getinfo(name)
            remote.hold(entry.header_offset, next(s for s in starts if s > entry.header_offset))
            return proof.read(entry)

        said = read("proof.json")
        if str(json.loads(said).get("run_url")).rsplit("/", 1)[-1] != run:
            raise Stop("the proof that run keeps is of another run")
        names = {
            item["after"]
            for look in json.loads(said).get("looks", [])
            if look["check"] in checks
            for item in look["items"]
            if item["kind"] == "film" and item.get("after")
        }
        there = set(proof.namelist())
        for name in sorted(names & there):
            if not name.startswith("looks/") or ".." in name.split("/"):
                raise Stop("the proof names a file outside its pictures")
            to = os.path.join(into, name)
            os.makedirs(os.path.dirname(to), exist_ok=True)
            with open(to, "wb") as file:
                file.write(read(name))
    with open(os.path.join(into, "proof.json"), "wb") as file:
        file.write(said)
    print(
        f"Took {len(names & there)} films of the base commit's proof: "
        f"{remote.taken / 1e6:.1f} MB of its {remote.size / 1e6:.1f} MB."
    )


def late(*_):
    raise Stop(f"it took more than {SECONDS} seconds")


def main():
    _, run, checks, into = sys.argv
    signal.signal(signal.SIGALRM, late)
    signal.alarm(SECONDS)
    try:
        # What an earlier download left is no film of this proof.
        if os.path.lexists(into):
            shutil.rmtree(into)
        if not re.fullmatch(r"\d+", run):
            raise Stop("the plan names no run")
        take(run, checks.split(), into)
    except Stop as why:
        print(f"No films of the base commit's proof: {why}.")
    except urllib.error.HTTPError as why:
        print(f"No films of the base commit's proof: GitHub answered {why.code}.")
    except Exception as why:  # Its words may hold the storage's address.
        print(f"No films of the base commit's proof: {type(why).__name__}.")


main()
