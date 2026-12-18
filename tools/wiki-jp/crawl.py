#!/usr/bin/env -S uv run
# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""A slow, open crawler for one wiki, run by a person (docs/adr/0011).

Commands: probe (at most three requests, saves nothing), fetch, status (no request),
clear-stop. Every rule is in the module constants or in one place in the code; there is no
flag that turns a rule off.
"""

from __future__ import annotations

import argparse
import fcntl
import gzip
import hashlib
import http.client
import json
import math
import os
import random
import re
import sys
import time
from collections import Counter, deque
from dataclasses import dataclass
from datetime import datetime, timedelta
from functools import lru_cache
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import quote, unquote, urljoin, urlsplit

SOURCES = Path(__file__).resolve().parents[2] / "sources"
DEFAULT_BASE = "https://wikiwiki.jp"
WIKI_PREFIX = "/dominiondeck/"
AGENT_TOKEN = "polite-research-crawler"
MIN_INTERVAL = 5.0
MAX_DELAY = 600.0  # the longest gap this tool waits for: --interval and Crawl-delay above it are refused
MAX_PAGES = 1000
JITTER_MAX = 3.0
SLOW_SECONDS = 3.0
SLOW_WAIT = 60.0
MAX_BODY = 5_000_000
TIMEOUT = 30
DEFAULT_WINDOW = "01:00-07:00"
# Decoded page names of other users' information and system pages are never fetched.
EXCLUDED_NAME_PREFIXES = ("コメント/", "Comments/", ":")
NON_PAGE_EXTENSIONS = (".png", ".jpg", ".jpeg", ".gif", ".webp", ".svg", ".ico", ".css", ".js",
                       ".pdf", ".zip", ".gz", ".mp3", ".mp4", ".woff", ".woff2")
# A challenge or maintenance screen is small; a long page that mentions these words is not one.
# The words of a challenge or maintenance screen: in the title or the first heading of a page of any
# size, and anywhere in a small body.
TITLE_MARKERS = ("just a moment", "attention required", "checking your browser", "under maintenance",
                 "メンテナンス中")
BODY_MARKERS = TITLE_MARKERS + ("cf-browser-verification", "challenges.cloudflare.com", "cf-challenge")
CHALLENGE_MAX_BYTES = 20_000
PROBE_WORDS = ("comment", "pcmt", "zawazawa")
REDIRECTS = (301, 302, 303, 307, 308)
VOID = frozenset("area base br col embed hr img input link meta param source track wbr".split())


class Stop(Exception):
    """The run ends at once and a stop record is written."""


class Done(Exception):
    """The run ends normally."""


class Blocked(Exception):
    """A stop record exists: nothing is requested, and the record is left as it is."""


class ConfigError(Exception):
    pass


class Clock:
    def time(self) -> float:
        return time.time()

    def sleep(self, seconds: float) -> None:
        time.sleep(seconds)

    def jitter(self) -> float:
        return random.uniform(0, JITTER_MAX)


@dataclass(frozen=True)
class Hooks:
    """Test-only: a fake clock, a data directory outside sources/, and loopback-only requests."""

    clock: Clock
    any_data_dir: bool = True
    loopback_only: bool = True


# ---- robots.txt ------------------------------------------------------------------------------


@lru_cache(maxsize=None)
def _pattern(rule: str) -> re.Pattern[str]:
    anchored = rule.endswith("$")
    body = rule[:-1] if anchored else rule
    return re.compile("".join(".*" if c == "*" else re.escape(c) for c in body) + (r"\Z" if anchored else ""))


@dataclass
class Robots:
    rules: list[tuple[bool, str]]
    crawl_delay: float
    sitemaps: list[str]

    def allows(self, target: str) -> bool:
        """Longest matching rule wins; on a tie Allow wins; no match means allowed."""
        best = (-1, True)
        for allow, rule in self.rules:
            if rule and _pattern(rule).match(target):
                best = max(best, (len(rule), allow))
        return best[1]


def parse_robots(text: str) -> Robots:
    if "\0" in text or re.search(r"<(!doctype|html)", text[:1000], re.I):
        raise ValueError("robots.txt is not a robots file")
    groups, sitemaps, current, in_agents = [], [], None, False
    for raw in text.splitlines():
        line = raw.split("#", 1)[0].strip()
        if ":" not in line:
            continue
        key, value = (part.strip() for part in line.split(":", 1))
        key = key.lower()
        if key == "user-agent":
            if current is None or not in_agents:
                current = ([], [], 0.0)
                groups.append(current)
            current[0].append(value.lower())
            in_agents = True
            continue
        in_agents = False
        if key == "sitemap":
            sitemaps.append(value)
        elif current is None:
            continue
        elif key in ("allow", "disallow"):
            current[1].append((key == "allow", value))
        elif key == "crawl-delay":
            try:
                seconds = float(value)
            except ValueError:
                seconds = math.nan
            if not (math.isfinite(seconds) and seconds >= 0):
                raise ValueError(f"Crawl-delay {value!r} is not a number of seconds")
            groups[-1] = current = (current[0], current[1], max(current[2], seconds))
    chosen = [g for g in groups if any(a == AGENT_TOKEN or a.startswith(AGENT_TOKEN + "/") for a in g[0])]
    chosen = chosen or [g for g in groups if "*" in g[0]]
    return Robots([r for g in chosen for r in g[1]], max((g[2] for g in chosen), default=0.0), sitemaps)


# ---- URLs and HTML -----------------------------------------------------------------------------


def has_dot_segment(path: str) -> bool:
    """A segment that is . or .. as written, percent-encoded, or encoded twice."""
    return any(unquote(unquote(segment)) in (".", "..") for segment in path.split("/"))


def plain_form(url: str) -> str | None:
    """The URL in the one form we send: ASCII, upper-case percent escapes, no query, fragment, dot
    segment, space or backslash. None for any URL that is not already in that form."""
    if not (url.isascii() and url.isprintable()) or any(c in url for c in "?# \\"):
        return None
    parts = urlsplit(url)
    if parts.scheme not in ("http", "https") or not parts.netloc or not parts.path or has_dot_segment(parts.path):
        return None
    path = re.sub(r"%[0-9a-fA-F]{2}", lambda m: m.group().upper(), quote(parts.path, safe="/:@!$&'()*+,;=-._~%"))
    return f"{parts.scheme}://{parts.netloc}{path}"


def canonical(href: str, page_url: str, origin: str) -> str | None:
    """The one form of an in-wiki page URL, or None for anything we would never fetch."""
    href = href.strip()
    if has_dot_segment(re.split(r"[?#]", href, 1)[0]):
        return None
    full = urljoin(page_url, href).split("#", 1)[0]
    if "?" in full:
        return None
    parts = urlsplit(full)
    if f"{parts.scheme}://{parts.netloc}" != origin or not parts.path.startswith(WIKI_PREFIX):
        return None
    return plain_form(origin + quote(parts.path, safe="/:@!$&'()*+,;=-._~%"))


def page_name(url: str) -> str:
    return unquote(urlsplit(url).path[len(WIKI_PREFIX):])


def excluded(url: str) -> bool:
    name = page_name(url)
    return name.startswith(EXCLUDED_NAME_PREFIXES) or name.lower().endswith(NON_PAGE_EXTENSIONS)


def parse_selector(text: str) -> tuple[str, str, str]:
    m = re.fullmatch(r"([A-Za-z0-9]*)(?:#([\w-]+))?(?:\.([\w-]+))?", text.strip())
    if not m:
        raise ConfigError(f"strip.json: unsupported selector {text!r} (tag, #id, .class, tag.class, tag#id)")
    return m.group(1).lower(), m.group(2) or "", m.group(3) or ""


def _ident(attrs: dict) -> str:
    return f"{attrs.get('class') or ''} {attrs.get('id') or ''}".lower()


def should_strip(tag: str, attrs: dict, extra: list[tuple[str, str, str]]) -> bool:
    if tag == "form" or "comment" in _ident(attrs):
        return True
    classes = (attrs.get("class") or "").split()
    return any((not t or t == tag) and (not i or i == attrs.get("id")) and (not c or c in classes)
               for t, i, c in extra)


class Stripper(HTMLParser):
    """Copies the page, leaving out forms, comment elements and the selectors of strip.json.

    A removed element ends at its own end tag. If it is never closed, it ends where the end tag of
    its parent (or of any element still open around it) comes, or at the end of the page. A non-void
    element written with /> is an open tag, as in a browser. `kept` holds the open elements we
    copied; `skipped` holds the open elements inside the removed one (the first is its root).
    """

    def __init__(self, extra):
        super().__init__(convert_charrefs=False)
        self.extra, self.out, self.kept, self.skipped = extra, [], [], []

    def handle_starttag(self, tag, attrs):
        if self.skipped:
            if tag not in VOID:
                self.skipped.append(tag)
        elif should_strip(tag, dict(attrs), self.extra):
            if tag not in VOID:
                self.skipped = [tag]
        else:
            self.out.append(self.get_starttag_text())
            if tag not in VOID:
                self.kept.append(tag)

    def handle_startendtag(self, tag, attrs):
        if tag not in VOID:
            self.handle_starttag(tag, attrs)
        elif not self.skipped and not should_strip(tag, dict(attrs), self.extra):
            self.out.append(self.get_starttag_text())

    def handle_endtag(self, tag):
        if self.skipped:
            if tag in self.skipped:
                del self.skipped[len(self.skipped) - 1 - self.skipped[::-1].index(tag):]
            elif tag in self.kept:
                self.skipped = []
                self._close(tag)
        else:
            self._close(tag)

    def _close(self, tag):
        self.out.append(f"</{tag}>")
        if tag in self.kept:
            del self.kept[len(self.kept) - 1 - self.kept[::-1].index(tag):]

    def _keep(self, text):
        if not self.skipped:
            self.out.append(text)

    def handle_data(self, data): self._keep(data)
    def handle_entityref(self, name): self._keep(f"&{name};")
    def handle_charref(self, name): self._keep(f"&#{name};")
    def handle_comment(self, data): self._keep(f"<!--{data}-->")
    def handle_decl(self, decl): self._keep(f"<!{decl}>")
    def handle_pi(self, data): self._keep(f"<?{data}>")
    def unknown_decl(self, data): self._keep(f"<![{data}]>")


def strip_html(text: str, extra) -> str:
    parser = Stripper(extra)
    parser.feed(text)
    parser.close()
    return "".join(parser.out)


class Links(HTMLParser):
    def __init__(self):
        super().__init__()
        self.hrefs: list[str] = []

    def handle_starttag(self, tag, attrs):
        if tag == "a" and dict(attrs).get("href"):
            self.hrefs.append(dict(attrs)["href"])


def links_of(html: str) -> list[str]:
    parser = Links()
    parser.feed(html)
    return parser.hrefs


class Survey(HTMLParser):
    """Counts elements that contain a form or whose class or id holds a probe word. Names only."""

    def __init__(self):
        super().__init__()
        self.stack: list[list] = []
        self.found: Counter[str] = Counter()

    def handle_starttag(self, tag, attrs):
        if tag in VOID:
            return
        a = dict(attrs)
        flagged = tag == "form" or any(w in _ident(a) for w in PROBE_WORDS)
        if tag == "form":
            for entry in self.stack:
                entry[2] = True
        self.stack.append([tag, f'<{tag} class="{a.get("class") or ""}" id="{a.get("id") or ""}">', flagged])

    def _pop(self, index):
        for _, label, flagged in self.stack[index:]:
            if flagged:
                self.found[label] += 1
        del self.stack[index:]

    def handle_endtag(self, tag):
        for i in range(len(self.stack) - 1, -1, -1):
            if self.stack[i][0] == tag:
                return self._pop(i)

    def close(self):
        super().close()
        self._pop(0)


# ---- window, files -----------------------------------------------------------------------------


def parse_window(text: str) -> tuple[int, int] | None:
    if text == "any":
        return None
    m = re.fullmatch(r"([0-9]{2}):([0-9]{2})-([0-9]{2}):([0-9]{2})", text)
    if not m or not (int(m[1]) < 24 and int(m[3]) < 24 and int(m[2]) < 60 and int(m[4]) < 60):
        raise ConfigError(f"--window must be HH:MM-HH:MM or any, got {text!r}")
    start, end = int(m[1]) * 60 + int(m[2]), int(m[3]) * 60 + int(m[4])
    if start == end:
        raise ConfigError("--window is empty")
    return start, end


def in_window(window, ts: float) -> bool:
    if window is None:
        return True
    now = datetime.fromtimestamp(ts)
    minute = now.hour * 60 + now.minute
    start, end = window
    return start <= minute < end if start < end else minute >= start or minute < end


def seconds_until_open(window, ts: float) -> float:
    now = datetime.fromtimestamp(ts)
    start = now.replace(hour=window[0] // 60, minute=window[0] % 60, second=0, microsecond=0)
    return (start if start.timestamp() > ts else start + timedelta(days=1)).timestamp() - ts


class Store:
    """The data directory. Append-only index and log; nothing here is ever rewritten in place."""

    def __init__(self, root: Path, clock: Clock):
        self.root, self.clock = root, clock
        self.index_path, self.log_path = root / "index.jsonl", root / "requests.log"
        self.events_path, self.stop_path = root / "events.log", root / "stop.json"

    def stamp(self, ts: float | None = None) -> str:
        return datetime.fromtimestamp(self.clock.time() if ts is None else ts).astimezone().isoformat(timespec="milliseconds")

    def append(self, path: Path, line: str) -> None:
        self.root.mkdir(parents=True, exist_ok=True)
        with open(path, "a", encoding="utf-8") as f:
            f.write(line + "\n")
            f.flush()
            os.fsync(f.fileno())

    def records(self) -> list[dict]:
        if not self.index_path.exists():
            return []
        return [json.loads(l) for l in self.index_path.read_text(encoding="utf-8").splitlines() if l.strip()]

    def stop_record(self) -> dict | None:
        return json.loads(self.stop_path.read_text(encoding="utf-8")) if self.stop_path.exists() else None

    def write_stop(self, reason: str) -> None:
        self.root.mkdir(parents=True, exist_ok=True)
        self.stop_path.write_text(json.dumps({"time": self.stamp(), "reason": reason}, ensure_ascii=False), encoding="utf-8")
        self.append(self.events_path, f"{self.stamp()}\tstop\t{reason}")

    def last_request_end(self) -> float | None:
        if not self.log_path.exists() or not (lines := self.log_path.read_text(encoding="utf-8").splitlines()):
            return None
        fields = lines[-1].split("\t")
        return datetime.fromisoformat(fields[0]).timestamp() + int(fields[4]) / 1000

    def last_delay(self) -> float:
        """The Crawl-delay in force at the end of the last run that read robots.txt."""
        if not self.events_path.exists():
            return 0.0
        found = 0.0
        for line in self.events_path.read_text(encoding="utf-8").splitlines():
            fields = line.split("\t")
            if len(fields) == 3 and fields[1] == "crawl-delay":
                found = float(fields[2])
        return found

    def save_page(self, url: str, data: bytes) -> str:
        rel = f"pages/{hashlib.sha1(url.encode()).hexdigest()}.html.gz"
        (self.root / "pages").mkdir(parents=True, exist_ok=True)
        tmp = self.root / (rel + ".part")
        tmp.write_bytes(gzip.compress(data, mtime=0))
        os.replace(tmp, self.root / rel)
        return rel

    def lock(self):
        self.root.mkdir(parents=True, exist_ok=True)
        handle = open(self.root / "run.lock", "a")
        try:
            fcntl.flock(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except OSError:
            handle.close()
            return None
        return handle


# ---- configuration -----------------------------------------------------------------------------


@dataclass(frozen=True)
class Config:
    origin: str
    data_dir: Path
    interval: float
    contact: str
    max_pages: int | None
    window: tuple[int, int] | None
    wait_for_window: bool


def user_agent(interval: float, contact: str) -> str:
    extra = f"; {contact}" if contact else ""
    return f"{AGENT_TOKEN}/0.1 (personal non-commercial research; one request per {interval:g} s; obeys robots.txt{extra})"


def make_config(args, hooks: Hooks | None) -> Config:
    parts = urlsplit(args.base_url)
    if parts.scheme not in ("http", "https") or not parts.hostname:
        raise ConfigError("--base-url must be http(s)://host[:port]")
    data_dir = Path(args.data_dir).expanduser().resolve()
    if not (hooks and hooks.any_data_dir):
        try:
            inside = data_dir != SOURCES.resolve() and data_dir.relative_to(SOURCES.resolve()) is not None
        except ValueError:
            inside = False
        if not inside:
            raise ConfigError(f"the data directory must be inside {SOURCES}")
    interval = getattr(args, "interval", 10.0)
    if not (math.isfinite(interval) and MIN_INTERVAL <= interval <= MAX_DELAY):
        raise ConfigError(f"--interval must be a finite number of seconds, at least {MIN_INTERVAL:g} and at most {MAX_DELAY:g}")
    max_pages = getattr(args, "max_pages", None)
    if max_pages is not None and not 1 <= max_pages <= MAX_PAGES:
        raise ConfigError(f"--max-pages must be from 1 to {MAX_PAGES}")
    if getattr(args, "sample", 0) < 0:
        raise ConfigError("--sample must not be negative")
    contact = getattr(args, "contact", "") or ""
    if not (contact.isascii() and contact.isprintable()):
        raise ConfigError("--contact must be printable ASCII")
    window = parse_window(getattr(args, "window", "any")) if args.cmd == "fetch" else None
    return Config(f"{parts.scheme}://{parts.netloc}", data_dir, interval, contact,
                  max_pages, window, getattr(args, "wait_for_window", False))


def load_strip(root: Path) -> list[tuple[str, str, str]]:
    path = root / "strip.json"
    if not path.exists():
        return []
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
        items = data["selectors"] if isinstance(data, dict) else data
        return [parse_selector(s) for s in items]
    except (ValueError, KeyError, TypeError) as e:
        raise ConfigError(f"strip.json is not usable: {e}") from e


# ---- the crawler -------------------------------------------------------------------------------


@dataclass
class Reply:
    status: int
    headers: dict[str, str]
    body: bytes


class Crawler:
    def __init__(self, cfg: Config, store: Store, hooks: Hooks | None):
        self.cfg, self.store, self.hooks = cfg, store, hooks
        self.clock = hooks.clock if hooks else Clock()
        self.agent = user_agent(cfg.interval, cfg.contact)
        self.robots, self.robots_read = Robots([], 0.0, []), False
        self.delay = max(cfg.interval, store.last_delay())  # the Crawl-delay of the last run holds until robots.txt is read again
        last = store.last_request_end()
        self.next_at = 0.0 if last is None else last + self.delay + self.clock.jitter()
        self.slow_streak = self.page_requests = self.misses = self.saved = 0
        self.extra = load_strip(store.root)
        self.queue: deque[str] = deque()
        self.queued: set[str] = set()
        self.done: set[str] = set()

    # -- one request, with every rule that applies to all requests --

    def get(self, url: str, kind: str) -> Reply:
        """The only place a connection is opened. In order: robots, host, stop record, pace, log."""
        parts = urlsplit(url)
        if kind != "robots":  # the robots.txt request has no rules to obey yet
            if not self.robots_read:
                raise Stop(f"robots.txt has not been read; not requesting {url}")
            if not (self.eligible(url) if kind == "page" else self.permitted(url)):
                raise Stop(f"robots.txt or the page rules do not allow {url}")
        if plain_form(url) != url or f"{parts.scheme}://{parts.netloc}" != self.cfg.origin:
            raise Stop(f"{url} is not a plain address on {self.cfg.origin}")
        if self.hooks and self.hooks.loopback_only and parts.hostname != "127.0.0.1":
            raise Stop(f"test mode refuses the host {parts.hostname}")
        self.no_stop_record()
        if kind == "page" and self.cfg.max_pages is not None and self.page_requests >= self.cfg.max_pages:
            raise Done(f"--max-pages {self.cfg.max_pages} reached")
        wait = self.next_at - self.clock.time()
        if wait > MAX_DELAY + JITTER_MAX + 1:
            raise Stop(f"the next request is {wait:.0f} s away, more than this tool waits ({MAX_DELAY:g} s): "
                       "the clock has moved, or the log holds a longer delay")
        if wait > 0:
            self.clock.sleep(wait)
        self.no_stop_record()  # one may have been written while this run waited
        if not in_window(self.cfg.window, self.clock.time()):
            raise Done("the time window closed")
        self.page_requests += kind == "page"
        connect = http.client.HTTPSConnection if parts.scheme == "https" else http.client.HTTPConnection
        started = self.clock.time()
        headers = {"User-Agent": self.agent, "Accept": "text/html,application/xml;q=0.9,text/plain;q=0.8",
                   "Accept-Encoding": "identity", "Connection": "close"}
        conn, status, body, reply_headers = None, "ERR", b"", {}
        try:
            conn = connect(parts.hostname, parts.port, timeout=TIMEOUT)
            conn.request("GET", url[len(self.cfg.origin):], headers=headers)
            response = conn.getresponse()
            status, body = response.status, response.read(MAX_BODY + 1)
            reply_headers = {k.lower(): v for k, v in response.getheaders()}
        except (OSError, http.client.HTTPException) as e:
            error = type(e).__name__
        else:
            error = None
        finally:
            if conn:
                conn.close()
        ended = self.clock.time()
        self.store.append(self.store.log_path, "\t".join(
            [self.store.stamp(started), "GET", url, str(status), str(round((ended - started) * 1000)), str(len(body))]))
        slow = ended - started > SLOW_SECONDS
        self.slow_streak = self.slow_streak + 1 if slow else 0
        pause = max(self.delay + self.clock.jitter(), SLOW_WAIT if slow else 0)
        self.next_at = ended + pause
        if error:
            raise Stop(f"network error {error} for {url}")
        if self.slow_streak >= 2:
            raise Stop(f"two slow responses (over {SLOW_SECONDS:g} s) in a row at {url}")
        return self.check(Reply(status, reply_headers, body), url, kind)

    def no_stop_record(self) -> None:
        if stop := self.store.stop_record():
            raise Blocked(f"a stop record exists ({stop['reason']})")

    def check(self, reply: Reply, url: str, kind: str) -> Reply:
        if "cf-mitigated" in reply.headers:
            raise Stop(f"cf-mitigated header at {url}")
        ok = {"robots": (200,), "sitemap": (200,), "page": (200, 404, 410, *REDIRECTS)}[kind]
        if reply.status not in ok:
            raise Stop(f"status {reply.status} for {url}")
        if len(reply.body) > MAX_BODY:
            raise Stop(f"body over {MAX_BODY} bytes at {url}")
        if reply.status != 200:
            return reply
        ctype = reply.headers.get("content-type", "").lower()
        wanted = {"robots": "text/plain", "sitemap": "xml", "page": "text/html"}[kind]
        if wanted not in ctype and not (kind == "robots" and "html" not in ctype):
            raise Stop(f"content type {ctype or 'missing'} at {url}")
        if self.is_challenge(reply):
            raise Stop(f"challenge or maintenance screen at {url}")
        return reply

    def is_challenge(self, reply: Reply) -> bool:
        text = self.text(reply)
        low = text.lower()
        heading = re.search(r"<h1[^>]*>(.*?)</h1>", text, re.I | re.S)
        shown = [m[1] for m in [re.search(r"<title[^>]*>(.*?)</title>", text, re.I | re.S), heading] if m]
        shown = [re.sub(r"<[^>]*>", "", part).lower() for part in shown]
        if any(w in part for part in shown for w in TITLE_MARKERS):
            return True
        return len(reply.body) < CHALLENGE_MAX_BYTES and any(w in low for w in BODY_MARKERS)

    @staticmethod
    def text(reply: Reply) -> str:
        match = re.search(r"charset=([\w-]+)", reply.headers.get("content-type", ""), re.I)
        try:
            return reply.body.decode(match[1] if match else "utf-8", errors="replace")
        except LookupError:
            return reply.body.decode("utf-8", errors="replace")

    # -- robots.txt and what may be fetched --

    def load_robots(self) -> None:
        url = self.cfg.origin + "/robots.txt"
        reply = self.get(url, "robots")
        try:
            robots = parse_robots(reply.body.decode("utf-8"))
        except ValueError as e:
            raise Stop(f"robots.txt is not usable: {e}") from e
        if robots.crawl_delay > MAX_DELAY:
            raise Stop(f"robots.txt asks for Crawl-delay {robots.crawl_delay:g} s; this tool waits at most {MAX_DELAY:g} s and does not shorten it")
        self.robots, self.robots_read = robots, True
        self.store.append(self.store.events_path, f"{self.store.stamp()}\tcrawl-delay\t{robots.crawl_delay:g}")
        self.delay = max(self.cfg.interval, robots.crawl_delay)
        self.next_at = max(self.next_at, self.clock.time() + self.delay + self.clock.jitter())

    def permitted(self, url: str) -> bool:
        """What robots.txt says about the path as sent and as decoded."""
        path = urlsplit(url).path
        return self.robots.allows(path) and self.robots.allows(unquote(path))

    def eligible(self, url: str) -> bool:
        return not excluded(url) and self.permitted(url)

    def admit(self, url: str | None) -> None:
        if url and url not in self.queued and url not in self.done and self.eligible(url):
            self.queued.add(url)
            self.queue.append(url)

    def build_frontier(self) -> None:
        origin = self.cfg.origin
        top = origin + WIKI_PREFIX
        self.done = {r["url"] for r in self.store.records()}
        self.admit(top)
        seeds = self.store.root / "seeds.txt"
        for line in seeds.read_text(encoding="utf-8").splitlines() if seeds.exists() else []:
            if line.strip() and not line.startswith("#"):
                self.admit(canonical(line, top, origin))
        for record in self.store.records():
            if record["file"]:
                page = gzip.decompress((self.store.root / record["file"]).read_bytes()).decode("utf-8")
                for href in links_of(page):
                    self.admit(canonical(href, record["url"], origin))

    # -- fetch --

    def fetch(self) -> None:
        if self.cfg.window and not in_window(self.cfg.window, self.clock.time()):
            if not self.cfg.wait_for_window:
                raise Done("outside the time window; no request made")
            while not in_window(self.cfg.window, self.clock.time()):
                self.clock.sleep(seconds_until_open(self.cfg.window, self.clock.time()) + 1)
        self.load_robots()
        self.build_frontier()
        while self.queue:
            url = self.queue.popleft()
            if url not in self.done:
                self.fetch_one(url)
        raise Done("the frontier is empty")

    def record(self, url: str, status: int, size: int, digest: str | None, file: str | None) -> None:
        self.store.append(self.store.index_path, json.dumps(
            {"url": url, "status": status, "time": self.store.stamp(), "bytes": size, "sha256": digest, "file": file}))
        self.done.add(url)

    def follow(self, url: str) -> tuple[str, Reply] | None:
        reply = self.get(url, "page")
        if reply.status not in REDIRECTS:
            return url, reply
        target = canonical(reply.headers.get("location", ""), url, self.cfg.origin)
        if target is None or not self.eligible(target):
            raise Stop(f"redirect from {url} to a place we do not fetch")
        self.record(url, reply.status, 0, None, None)
        if target in self.done:
            return None
        reply = self.get(target, "page")
        if reply.status in REDIRECTS:
            raise Stop(f"second redirect at {target}")
        return target, reply

    def fetch_one(self, url: str) -> None:
        if (got := self.follow(url)) is None:
            return
        url, reply = got
        if reply.status in (404, 410):
            self.record(url, reply.status, len(reply.body), None, None)
            self.misses += 1
            if self.misses >= 3:
                raise Stop("three 404 or 410 answers in a row")
            return
        self.misses = 0
        data = strip_html(self.text(reply), self.extra).encode("utf-8")
        rel = self.store.save_page(url, data)
        self.record(url, 200, len(reply.body), hashlib.sha256(data).hexdigest(), rel)
        self.saved += 1
        for href in links_of(data.decode("utf-8")):
            self.admit(canonical(href, url, self.cfg.origin))

    # -- probe --

    def sitemap_to_request(self) -> tuple[str | None, str]:
        listed = [u for u in self.robots.sitemaps if u.startswith(self.cfg.origin + "/")]
        if not listed:
            return None, "none listed on this host"
        if plain_form(listed[0]) != listed[0]:
            return None, "the listed address has a query or is not in the plain form we send"
        if not self.permitted(listed[0]):
            return None, "robots.txt does not allow it"
        return listed[0], ""

    def probe(self) -> None:
        origin, name = self.cfg.origin, WIKI_PREFIX.strip("/")
        self.load_robots()
        print(f"robots.txt: 200, {len(self.robots.rules)} rules for us, crawl-delay {self.robots.crawl_delay:g}")
        sitemap, why = self.sitemap_to_request()
        if sitemap:
            body = self.get(sitemap, "sitemap").body
            body = gzip.decompress(body) if body[:2] == b"\x1f\x8b" else body
            locs = re.findall(r"<loc>\s*(.*?)\s*</loc>", body.decode("utf-8", errors="replace"), re.S)
            print(f"sitemap: 200, {len(locs)} entries, {sum(name in l for l in locs)} mention {name}")
        else:
            print(f"sitemap: not requested ({why})")
        top = origin + WIKI_PREFIX
        reply = self.get(top, "page")
        if reply.status != 200:
            where = reply.headers.get("location", "")
            print(f"top page: {reply.status}" + (f", location {where} (not followed)" if where else ""))
            return
        html = self.text(reply)
        found = {c for h in links_of(html) if (c := canonical(h, top, origin))}
        print(f"top page: 200, {len(found)} in-wiki links")
        survey = Survey()
        survey.feed(html)
        survey.close()
        for label, count in sorted(survey.found.items()):
            print(f"  {count} x {label}")


# ---- commands ----------------------------------------------------------------------------------


def cmd_status(cfg: Config, store: Store, sample: int, hooks: Hooks | None) -> int:
    records = store.records()
    counts = Counter("saved" if r["file"] else str(r["status"]) for r in records)
    print("index: " + (", ".join(f"{k} {v}" for k, v in sorted(counts.items())) or "empty"))
    crawler = Crawler(cfg, store, hooks)
    crawler.build_frontier()
    print(f"frontier: {len(crawler.queue)} (robots.txt not applied here; it is read at the start of a run)")
    stop = store.stop_record()
    print("stop record: " + (f"{stop['time']} {stop['reason']}" if stop else "none"))
    for record in [r for r in records if r["file"]][:sample]:
        print(f"  {record['file']}")
    return 0


def cmd_clear_stop(store: Store, reason: str) -> int:
    stop = store.stop_record()
    if not stop:
        print("no stop record", file=sys.stderr)
        return 2
    store.append(store.events_path, f"{store.stamp()}\tclear-stop\t{reason}\t(was: {stop['reason']})")
    store.stop_path.unlink()
    print("stop record removed")
    return 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = parser.add_subparsers(dest="cmd", required=True)
    for name in ("probe", "fetch", "status", "clear-stop"):
        p = sub.add_parser(name)
        p.add_argument("--base-url", default=DEFAULT_BASE)
        p.add_argument("--data-dir", default=str(SOURCES / "wiki-jp-crawl"))
        if name in ("probe", "fetch"):
            p.add_argument("--interval", type=float, default=10.0, help=f"seconds, at least {MIN_INTERVAL:g}")
            p.add_argument("--contact", default="", help="your own text, appended to the User-Agent")
        if name == "fetch":
            p.add_argument("--max-pages", type=int, default=1000)
            p.add_argument("--window", default=DEFAULT_WINDOW, help="HH:MM-HH:MM local time, or any")
            p.add_argument("--wait-for-window", action="store_true")
        if name == "status":
            p.add_argument("--sample", type=int, default=0)
        if name == "clear-stop":
            p.add_argument("--reason", required=True)
    return parser


def main(argv: list[str] | None = None, hooks: Hooks | None = None) -> int:
    args = build_parser().parse_args(argv)
    clock = hooks.clock if hooks else Clock()
    try:
        cfg = make_config(args, hooks)
    except ConfigError as e:
        print(f"error: {e}", file=sys.stderr)
        return 2
    store = Store(cfg.data_dir, clock)
    if args.cmd == "clear-stop":
        return cmd_clear_stop(store, args.reason)
    if args.cmd == "status":
        try:
            return cmd_status(cfg, store, args.sample, hooks)
        except ConfigError as e:
            print(f"error: {e}", file=sys.stderr)
            return 2
    if (lock := store.lock()) is None:
        print("refused: another run holds the lock", file=sys.stderr)
        return 4
    crawler = None
    try:
        crawler = Crawler(cfg, store, hooks)
        crawler.no_stop_record()  # after the lock: a run that just ended may have written one
        crawler.fetch() if args.cmd == "fetch" else crawler.probe()
        return 0
    except Blocked as e:
        print(f"refused: {e}. Read it; clear-stop is for the human.", file=sys.stderr)
        return 3
    except ConfigError as e:
        print(f"error: {e}", file=sys.stderr)
        return 2
    except Done as e:
        print(f"done: {e}; saved {crawler.saved} pages")
        return 0
    except Stop as e:
        store.write_stop(str(e))
        print(f"STOPPED: {e}", file=sys.stderr)
        return 1
    finally:
        lock.close()


if __name__ == "__main__":
    sys.exit(main())
