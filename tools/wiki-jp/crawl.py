#!/usr/bin/env -S uv run
# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""A slow, open crawler for one wiki, run by a person (docs/adr/0011).

Commands: probe (at most three requests, saves nothing), fetch, get (a few named pages),
text (a saved page as readable text, no request), restrip (the saved pages stripped again, no request), status (no request), clear-stop. Every rule is in the module constants or in one place in the code; there is no
flag that turns a rule off.
"""

from __future__ import annotations

import argparse
import fcntl
import gzip
import hashlib
import html
import html.entities
import http.client
import json
import math
import os
import random
import re
import stat
import string
import sys
import time
import zlib
from collections import Counter, deque
from dataclasses import dataclass, field
from datetime import datetime, timedelta
from functools import lru_cache
from pathlib import Path
from urllib.parse import unquote, urljoin, urlsplit

SOURCES = Path(__file__).resolve().parents[2] / "sources"
DEFAULT_BASE = "https://wikiwiki.jp"
WIKI_PREFIX = "/dominiondeck/"
AGENT_TOKEN = "polite-research-crawler"
MIN_INTERVAL = 30.0
DEFAULT_INTERVAL = 60.0
MAX_DELAY = 600.0  # the longest gap this tool waits for: --interval and Crawl-delay above it are refused
DEFAULT_MAX_PAGES = 1000  # pages a run takes unless --max-pages says otherwise
MAX_PAGES = 3400  # the most --max-pages accepts; a run lasts longer, the rate the site sees is the same
GET_MAX_PER_RUN = 5  # names one `get` takes
GET_MAX_PER_DAY = 20  # page requests in any 24 hours, from requests.log or the index lines (the larger count), whatever command made them
GET_REFRESH_DAYS = 7  # a saved page is fetched again with --refresh only when its copy is at least this old
DAY = 86400.0
SEEN_MAX = 100  # characters of a response header kept in a stop record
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
# The words of a challenge or maintenance screen: in the title or the first heading of a page of any
# size, and anywhere in a small body.
TITLE_MARKERS = ("just a moment", "attention required", "checking your browser", "under maintenance",
                 "メンテナンス中")
BODY_MARKERS = TITLE_MARKERS + ("cf-browser-verification", "challenges.cloudflare.com", "cf-challenge")
CHALLENGE_MAX_BYTES = 20_000
PROBE_WORDS = ("comment", "pcmt", "zawazawa")
# A class or id holding one of these words marks an element removed by default ("pcmt" is the wiki engine's own comment plugin).
REMOVED_WORDS = ("comment", "pcmt")
# The wiki's older in-page comment form is a list item "text -- name <element with this word in its class>". The element goes
# by REMOVED_WORDS; the name before it goes with it (see strip_html).
DATE_WORD = "comment_date"
# The separator: two hyphens with, on each side, whitespace (a non-breaking space or a line break too), &nbsp; as the tokenizer's
# text holds it, or the edge of the text chunk. "&#45;&#45;" and a longer run of hyphens are not it.
NAME_SEPARATOR = re.compile(r"(?:(?<!\S)|(?<=&nbsp;))--(?:&nbsp;|\s|\Z)")
# What a name may hold besides text: these elements only. Any other element in the span (br too) means the span is not a name.
NAME_INLINE = frozenset("a b strong i em span small font u s del ins code".split())
NAME_MAX = 40  # characters of a name, whitespace collapsed; a longer span is kept
MAX_DEPTH = 100  # elements open at once; a page nested deeper is cut there
CHALLENGE_SCAN = 100_000  # characters of a page read for the challenge words
REDIRECTS = (301, 302, 303, 307, 308)
NEW = ".new"  # the suffix of the page restrip writes beside the old one
DATA_FILES = ("index.jsonl", "requests.log", "events.log", "stop.json", "run.lock", "strip.json", "seeds.txt", "robots.txt",
              "cut-pages.tsv")
HOST_LOCK_DIR = ".polite-research-crawler"  # under the home directory, created on first use
CUT_CHECK_FIRST, CUT_CHECK_EVERY = 20, 100  # pages saved in a run at which more than half cut stops it
CUT_CHECK_SHORT = 5  # a run that saved this many is checked once more at its end, with a warning only
UNRESERVED = frozenset(string.ascii_letters + string.digits + "-._~")
PATH_SAFE = UNRESERVED | frozenset("/:@!$&'()*+,;=")
QUERY_SAFE = PATH_SAFE | frozenset("?")


class Stop(Exception):
    """The run ends at once and a stop record is written. `seen` is what the response that caused it
    said: its status and the headers cf-mitigated and Retry-After (empty when no response did)."""

    def __init__(self, message: str, seen: dict | None = None):
        super().__init__(message)
        self.seen = seen or {}


class Done(Exception):
    """The run ends normally."""


class Blocked(Exception):
    """A stop record exists: nothing is requested, and the record is left as it is."""


class ConfigError(Exception):
    pass


class Clock:
    def time(self) -> float:
        """The wall clock: only for the time window and the stamps in the logs."""
        return time.time()

    def monotonic(self) -> float:
        """The pace: a step of the wall clock does not move it."""
        return time.monotonic()

    def sleep(self, seconds: float) -> None:
        time.sleep(seconds)

    def jitter(self) -> float:
        return random.uniform(0, JITTER_MAX)


@dataclass(frozen=True)
class Hooks:
    """Test-only: a fake clock, a data directory outside sources/, loopback-only requests, and a
    directory for the host lock other than the one under the home directory."""

    clock: Clock
    any_data_dir: bool = True
    loopback_only: bool = True
    lock_dir: Path | None = None


def seconds(text: str, what: str) -> float:
    """A wait read from outside the code (robots.txt, events.log): from 0 to MAX_DELAY, or the run stops."""
    try:
        value = float(text)
    except ValueError:
        value = math.nan
    if not 0 <= value <= MAX_DELAY:
        raise Stop(f"{what} {text!r} is not a number of seconds from 0 to {MAX_DELAY:g}; this tool does not shorten a wait")
    return value


def one_line(text: str) -> str:
    return "".join(c if c.isprintable() else " " for c in text)


def seen_text(seen) -> str:
    """What a refusal said, for the STOPPED line and for status: ' (status 429, cf-mitigated: challenge, Retry-After: 120)', or ''."""
    if not isinstance(seen, dict):
        return ""
    parts = [f"status {seen['status']}"] if seen.get("status") is not None else []
    parts += [f"{label}: {seen[key]}" for key, label in (("cf_mitigated", "cf-mitigated"), ("retry_after", "Retry-After")) if seen.get(key)]
    return one_line(f" ({', '.join(parts)})") if parts else ""


def parses_as_time(text: str) -> bool:
    try:
        datetime.fromisoformat(text)
    except ValueError:
        return False
    return True


# ---- URLs ---------------------------------------------------------------------------------------


def _form(text: str, safe: frozenset[str]) -> str:
    """Percent-encoding in upper case, unreserved characters decoded, every other character not in
    `safe` percent-encoded as UTF-8."""
    def one(m: re.Match) -> str:
        piece = m.group()
        if len(piece) == 3:
            char = chr(int(piece[1:], 16))
            return char if char in UNRESERVED else piece.upper()
        return piece if piece in safe else "".join(f"%{b:02X}" for b in piece.encode())
    return re.sub(r"%[0-9A-Fa-f]{2}|.", one, text, flags=re.S)


def remove_dot_segments(path: str) -> str:
    """RFC 3986 5.2.4 for an absolute path. urljoin leaves the dots of an absolute href in place."""
    out: list[str] = []
    segments = path.split("/")[1:]
    for segment in segments:
        if segment == "..":
            out = out[:-1]
        elif segment != ".":
            out.append(segment)
    return "/" + "/".join(out + ([""] if segments and segments[-1] in (".", "..") else []))


def canonical(href: str, base: str) -> str | None:
    """The one form of a link: resolved against the URL of the page it is on, then scheme and host in
    lower case, percent-encoding in upper case, unreserved characters decoded, non-ASCII as UTF-8.
    This form is judged, sent and logged. None for anything but http(s), an empty host, or a path
    that still holds a dot segment, a backslash or a control character in any encoding."""
    href = re.sub(r"[\t\n\r]", "", href.strip("".join(map(chr, range(0x21)))))
    try:
        if re.match(r"([a-zA-Z][\w+.-]*:)?//", href) and not urlsplit(href).hostname:
            return None
        joined = urljoin(base, href).split("#", 1)[0]
        parts = urlsplit(joined)
        if parts.scheme not in ("http", "https") or not parts.hostname:
            return None
        path = _form(remove_dot_segments(parts.path or "/"), PATH_SAFE)
        query = "?" + _form(parts.query, QUERY_SAFE) if "?" in joined else ""
    except (ValueError, UnicodeError):
        return None
    for form in decodings(path):
        if "\\" in form or re.search(r"[\x00-\x1f\x7f-\x9f]", form) or {".", ".."} & set(form.split("/")):
            return None
    return f"{parts.scheme}://{parts.netloc.lower()}{path}{query}"


def decodings(text: str) -> list[str]:
    """The text, then its percent-decoding, again and again until it stops changing. A server may
    decode more than once, so every rule is judged on every one of these forms."""
    forms = [text]
    while (decoded := unquote(forms[-1])) != forms[-1]:
        forms.append(decoded)
    return forms


def excluded(url: str) -> bool:
    return any(name.startswith(EXCLUDED_NAME_PREFIXES) or name.lower().endswith(NON_PAGE_EXTENSIONS)
               for name in decodings(urlsplit(url).path[len(WIKI_PREFIX):]))


def canonical_origin(url: str) -> str | None:
    """scheme://host[:port] in its one form: host in lower case, one form of an international name, no
    trailing dot, the port a plain number and absent when it is the scheme's default. None for anything
    but an http(s) address with a host."""
    try:
        parts = urlsplit(url)
        host, port = parts.hostname, parts.port
        host = (host or "").rstrip(".").encode("idna").decode("ascii")
    except (ValueError, UnicodeError):
        return None
    if parts.scheme not in ("http", "https") or not host:
        return None
    default = 443 if parts.scheme == "https" else 80
    return f"{parts.scheme}://" + (f"[{host}]" if ":" in host else host) + ("" if port in (None, default) else f":{port}")


def host_key(origin: str) -> str | None:
    """The host and the port its scheme means: https://h, https://h:443 and https://H. are one."""
    canon = canonical_origin(origin)
    if canon is None:
        return None
    parts = urlsplit(canon)
    return f"{parts.hostname}:{parts.port or (443 if parts.scheme == 'https' else 80)}"


def page_file(url: str) -> str:
    return f"pages/{hashlib.sha1(url.encode()).hexdigest()}.html.gz"


# ---- robots.txt ------------------------------------------------------------------------------


@lru_cache(maxsize=None)
def _pattern(rule: str) -> re.Pattern[str]:
    anchored = rule.endswith("$")
    body = rule[:-1] if anchored else rule
    return re.compile("".join(".*" if c == "*" else re.escape(c) for c in body) + (r"\Z" if anchored else ""))


def _verdict(target: str, rules: list[tuple[bool, str]]) -> bool:
    """Longest matching rule wins; on a tie Allow wins; no match means allowed."""
    best = (-1, True)
    for allow, rule in rules:
        if rule and _pattern(rule).match(target):
            best = max(best, (len(rule), allow))
    return best[1]


def decode_robots(body: bytes) -> str:
    """UTF-8 without a byte order mark; a file that does not decode is not usable (ValueError)."""
    return body.decode("utf-8-sig")


@dataclass
class Robots:
    rules: list[tuple[bool, str]]
    crawl_delay: float
    sitemaps: list[str]

    def allows(self, path: str) -> bool:
        """Every decoding of the path, against the rules as written and fully decoded: all must allow it."""
        decoded = [(a, decodings(r)[-1]) for a, r in self.rules]
        return all(_verdict(form, rules) for form in decodings(path) for rules in (self.rules, decoded))


def parse_robots(text: str) -> Robots:
    """A line that is not blank, not a comment and not 'name: value' makes the file unusable (ValueError),
    wherever it stands. Before the first User-agent line only Sitemap and Crawl-delay may stand, and other
    fields after it are ignored. The largest Crawl-delay anywhere counts."""
    if "\0" in text or re.search(r"<(!doctype|html)", text[:1000], re.I):
        raise ValueError("robots.txt is not a robots file")
    groups, sitemaps, current, in_agents, delay = [], [], None, False, 0.0
    for raw in text.splitlines():
        line = raw.split("#", 1)[0].strip()
        key, colon, value = (part.strip() for part in line.partition(":"))
        key = key.lower()
        if not line:
            continue
        if not colon or not key or re.search(r"\s", key):
            raise ValueError(f"a line that is not 'name: value': {one_line(line)[:40]!r}")
        if key == "user-agent" and colon:
            if current is None or not in_agents:
                current = ([], [])
                groups.append(current)
            current[0].append(value.lower())
            in_agents = True
            continue
        in_agents = False
        if key == "sitemap" and colon:
            sitemaps.append(value)
        elif key == "crawl-delay" and colon:
            delay = max(delay, seconds(value, "robots.txt Crawl-delay"))
        elif current is None:
            raise ValueError(f"a line before the first User-agent that this tool does not read: {one_line(line)[:40]!r}")
        elif key in ("allow", "disallow"):
            current[1].append((key == "allow", value))
    chosen = [g for g in groups if any(a == AGENT_TOKEN or a.startswith(AGENT_TOKEN + "/") for a in g[0])]
    chosen = chosen or [g for g in groups if "*" in g[0]]
    return Robots([r for g in chosen for r in g[1]], delay, sitemaps)


# ---- HTML --------------------------------------------------------------------------------------
#
# A page is read only as far as its markup is regular: markup this module reads without doubt, in
# which a browser's elements end where ours do or earlier and it makes no removed element we did not
# see. At the first irregularity the page is cut and nothing from there on is kept. The argument,
# case by case, is in docs/adr/0011. Each table below is part of it.

VOID = frozenset("area base br col embed hr img input link meta param source track wbr".split())
# Elements whose content a browser reads as text up to their own end tag.
RAW_TEXT = frozenset("script style textarea title xmp iframe noembed noframes".split())
# A browser may clone these with their attributes after closing them, so a removed one holds only text.
FORMATTING = frozenset("a b big code em font i nobr s small strike strong tt u".split())
ALWAYS_REMOVED = frozenset("form svg math".split())
IRREGULAR = frozenset("plaintext template frameset".split())
HEADINGS = frozenset("h1 h2 h3 h4 h5 h6".split())
# The start tags at which a browser may close an open element (or refuse to open one inside it).
CLOSED_BY = {
    "p": HEADINGS | frozenset("address article aside blockquote center details dialog dir div dl fieldset figcaption "
                              "figure footer form header hgroup hr listing main menu nav ol p pre search section "
                              "summary table ul xmp".split()),
    **dict.fromkeys(HEADINGS, HEADINGS),
    **{name: frozenset([name]) for name in ("a", "button", "form", "nobr", "noscript")},
}
# Where an element may start, and what may start directly inside one, so that a browser neither
# closes an element early nor moves the new one elsewhere.
PARENTS = {
    "head": {"html"}, "body": {"html"}, "li": {"ul", "ol", "menu"}, "dd": {"dl"}, "dt": {"dl"},
    "caption": {"table"}, "colgroup": {"table"}, "thead": {"table"}, "tbody": {"table"}, "tfoot": {"table"},
    "tr": {"table", "thead", "tbody", "tfoot"}, "td": {"tr"}, "th": {"tr"}, "col": {"colgroup", "table"},
    "option": {"select", "optgroup", "datalist"}, "optgroup": {"select"},
    "rb": {"ruby"}, "rtc": {"ruby"}, "rt": {"ruby", "rtc"}, "rp": {"ruby", "rtc"},
}
CHILDREN = {
    "html": {"head", "body"}, "head": {"base", "link", "meta", "title", "style", "script"},
    "table": {"caption", "colgroup", "col", "thead", "tbody", "tfoot", "tr"},
    "thead": {"tr"}, "tbody": {"tr"}, "tfoot": {"tr"}, "tr": {"td", "th"}, "colgroup": {"col"},
    "select": {"option", "optgroup"}, "optgroup": {"option"},
}
WS_ONLY = frozenset("html head table thead tbody tfoot tr colgroup".split())
TEXT_ONLY = frozenset(["option"])
# Inside svg and math: the tags at which a browser leaves foreign content, reads HTML again, or reads
# raw text differently from HTML.
FOREIGN_BREAK = RAW_TEXT | frozenset(
    "b big blockquote body br center code dd div dl dt em embed font h1 h2 h3 h4 h5 h6 head hr i img li listing menu "
    "meta nobr ol p pre ruby s small span strong strike sub sup table tt u ul var noscript plaintext "
    "foreignobject desc annotation-xml mi mo mn ms mtext".split())
# A browser may make these without a tag in the page, so a selector may not name them by tag alone.
IMPLIED = frozenset("html head body tbody colgroup".split())

WS = " \t\n\f\r"
_S = r"[ \t\n\f\r]"
_NAME = r"[A-Za-z_:][-A-Za-z0-9_:.]*+"
_VALUE = r"""(?:"[^"]*+"|'[^']*+'|[^ \t\n\f\r"'=<>`]++)"""
START_TAG = re.compile(rf"<([A-Za-z][-A-Za-z0-9]*+)((?:{_S}++{_NAME}(?:{_S}*+={_S}*+{_VALUE})?+)*+){_S}*+(/?)>")
ATTR = re.compile(rf"({_NAME})(?:{_S}*={_S}*({_VALUE}))?")
END_TAG = re.compile(rf"</([A-Za-z][-A-Za-z0-9]*+){_S}*+>")
DOCTYPE = re.compile(rf"<!(?i:doctype){_S}[^<>]*>")
CONTROL = re.compile(r"[\x00-\x08\x0b\x0e-\x1f\x7f-\x9f]")
REFERENCE = re.compile(r"&(?:#[0-9]+|#[xX][0-9A-Fa-f]+|[A-Za-z][A-Za-z0-9]*);")


def parse_selector(text: str) -> tuple[str, str, str]:
    m = re.fullmatch(r"([A-Za-z0-9]*)(?:#([\w-]+))?(?:\.([\w-]+))?", text.strip())
    if not text.strip() or not m:
        raise ValueError(f"unsupported selector {text!r} (tag, #id, .class, tag.class, tag#id)")
    tag, ident, cls = m.group(1).lower(), m.group(2) or "", m.group(3) or ""
    if tag in IMPLIED and not (ident or cls):
        raise ValueError(f"selector {text!r}: a browser may make <{tag}> without a tag in the page; add an id or a class")
    return tag, ident, cls


def decoded(value: str) -> str | None:
    """A class or id as a browser reads it, or None when one of its & might be read in two ways."""
    for amp in re.finditer("&", value):
        ref = REFERENCE.match(value, amp.start())
        if not ref or not (ref[0][1] == "#" or ref[0][1:] in html.entities.html5):
            return None
    return html.unescape(value)


def should_strip(tag: str, ident: list[tuple[str, str]], extra: list[tuple[str, str, str]]) -> bool:
    """`ident` holds every class and id attribute of the tag, duplicates included, decoded."""
    if tag in ALWAYS_REMOVED or any(word in value.lower() for _, value in ident for word in REMOVED_WORDS):
        return True
    ids = {value for key, value in ident if key == "id"}
    classes = {c for key, value in ident if key == "class" for c in value.split()}
    return any((not t or t == tag) and (not i or i in ids) and (not c or c in classes) for t, i, c in extra)


@dataclass(frozen=True)
class Stripped:
    text: str
    removed: int  # elements removed
    cut: tuple[int, str] | None  # the byte offset of the first irregularity and what it is
    links: tuple[str, ...] = ()  # the href of every kept <a>
    survey: tuple[tuple[str, int], ...] = ()  # names only: forms, what holds one, and class or id with a probe word
    names_removed: int = 0  # names written before a removed comment date (a name is a span of text and inline elements)
    names_unsure: int = 0  # comment dates removed with the text before them kept, because it may not be a name (see drop_name_before_date)

    @property
    def to_end(self) -> bool:
        """Nothing from the cut on was kept."""
        return self.cut is not None


@dataclass
class Open:
    name: str
    removed: bool
    text_only: bool
    foreign: bool
    label: str
    flagged: bool
    has_form: bool = False
    # The text this element holds directly and has kept: (its index in `out`, the length of `links` there).
    texts: list[tuple[int, int]] = field(default_factory=list)
    # The nearest element that is not in NAME_INLINE, this one included, and whether a NAME_SEPARATOR stands in the text kept under
    # that element (in its own text or in an inline element inside it) since the last comment date removed under it.
    block: "Open | None" = None
    sep: bool = False


def token_at(text: str, pos: int) -> tuple[str, int, re.Match | None] | str:
    """The token that starts with the < at `pos`, as (kind, end, match), or why it is irregular."""
    if text.startswith("<!--", pos):
        close = text.find("-->", pos + 4)
        if text.startswith((">", "->"), pos + 4):
            return "a comment that ends as it starts (<!--> or <!--->)"
        if close < 0:
            return "a comment without its end"
        if "--!>" in text[pos:close]:
            return "--!> inside a comment"
        return "comment", close + 3, None
    for kind, pattern in (("doctype", DOCTYPE), ("start", START_TAG), ("end", END_TAG)):
        if m := pattern.match(text, pos):
            return kind, m.end(), m
    after = text[pos + 1:pos + 3]
    if after[:1] == "/":
        return "an end tag that is not well formed" if re.match("/[A-Za-z]", after) else "</ not followed by a letter"
    if re.match("[A-Za-z]", after):
        return "a start tag that is not well formed"
    return {"!": "a <! that is not a comment or a doctype", "?": "a processing instruction"}.get(after[:1], "a < that starts no tag")


def misplaced(name: str, stack: list[Open], seen: set[str], started: bool, closed: bool) -> str | None:
    """Why a browser might read this start tag otherwise than as a child of the innermost open
    element, or None."""
    parent = stack[-1] if stack else None
    where = parent.name if parent else ""
    if closed:
        return f"<{name}> after </body> or </html>"
    if parent and parent.foreign:
        return f"<{name}> inside svg or math" if name in FOREIGN_BREAK else None
    if parent and parent.text_only:
        return f"<{name}> inside <{where}>, which holds only text here"
    if name in IRREGULAR:
        return f"<{name}>"
    if name in seen:
        return f"a second <{name}>"
    if name == "html" and started:
        return "<html> after the page has begun"
    if name in PARENTS and where not in PARENTS[name]:
        return f"<{name}> inside <{where or 'nothing'}>"
    if where in CHILDREN and name not in CHILDREN[where]:
        return f"<{name}> directly inside <{where}>"
    for element in stack:
        if name in CLOSED_BY.get(element.name, ()):
            return f"<{name}> while <{element.name}> is open"
    return None


def strip_html(page: str, extra) -> Stripped:
    """The page up to its first irregularity, without forms, comment elements, the selectors of
    strip.json and HTML comments. A removed element goes with everything inside it, to its own end
    tag; every end tag must close the innermost open element. Only the text before the first
    control character is read, so no token runs past it."""
    out: list[str] = []
    links: list[str] = []
    survey: Counter[str] = Counter()
    stack: list[Open] = []
    seen: set[str] = set()  # html, head and body: each starts once
    removed = hidden = names = unsure = pos = 0  # hidden: removed elements open; names, unsure: see Stripped
    started = closed = False  # content has begun; </body> or </html> has passed
    noscript_end = None  # where a browser with scripting ends the open <noscript>
    bad = CONTROL.search(page)
    text = page[:bad.start()] if bad else page

    def tally(element: Open) -> None:
        if element.flagged or element.has_form:
            survey[element.label] += 1

    def result(at: int, why: str | None) -> Stripped:
        for element in stack:
            tally(element)
        cut = None if why is None else (len(text[:at].encode()), why)
        return Stripped("".join(out), removed, cut, tuple(links), tuple(sorted(survey.items())), names, unsure)

    def drop_name_before_date() -> None:
        """A comment date element starts here, inside the innermost open element (the owner), which is where its name stands. The
        last NAME_SEPARATOR in the text the owner holds directly since the date it last removed ends the comment's own text; what
        follows it is the writer's name and goes, with its links, but only if all of these hold: the span holds nothing but text
        and NAME_INLINE elements, its text is at most NAME_MAX characters, and it is not empty. Otherwise the span stays and
        `unsure` counts it. A date whose owner holds no separator of its own is counted too when a separator stands in the nearest
        element that is not in NAME_INLINE since its last date (the name may stand in a wrapper, or the separator in an inline
        element: the rule does not look there), and when the owner is an inline element holding text. The search starts at the
        owner's previous date, so a page costs time in proportion to its size. Nothing but the date's own element is ever removed
        without being checked, so the counter over-counts on purpose and the text is never lost to the rule."""
        nonlocal names, unsure
        owner = stack[-1] if stack else None
        if owner is None:
            return
        texts, owner.texts = owner.texts, []
        seen_sep, owner.block.sep = owner.block.sep, False
        for i, links_at in reversed(texts):
            if seps := list(NAME_SEPARATOR.finditer(out[i])):
                break
        else:
            unsure += seen_sep or (owner.name in NAME_INLINE and any(out[i].strip() for i, _ in texts))
            return
        keep = seps[-1].end()
        span = out[i + 1:]
        name = " ".join(html.unescape(out[i][keep:] + "".join(c for c in span if not c.startswith("<"))).split())
        if not name:
            return  # an empty name: nothing but the date goes
        tags = [re.match(r"</?([A-Za-z][-A-Za-z0-9]*)", c) for c in span if c.startswith("<")]
        if len(name) > NAME_MAX or not all(t and t[1].lower() in NAME_INLINE for t in tags):
            unsure += 1
            return
        out[i:] = [out[i][:keep]]
        del links[links_at:]
        names += 1

    while pos < len(text):
        if text[pos] != "<":
            stop = text.find("<", pos)
            stop = len(text) if stop < 0 else stop
            if text[pos:stop].strip(WS):
                if closed or (stack and stack[-1].name in WS_ONLY):
                    return result(pos, "text after </body> or </html>" if closed else f"text directly inside <{stack[-1].name}>")
                started = True
            if not hidden:
                chunk = text[pos:stop]
                if stack:
                    stack[-1].texts.append((len(out), len(links)))
                    if "--" in chunk and NAME_SEPARATOR.search(chunk):
                        stack[-1].block.sep = True
                out.append(chunk)
            pos = stop
            continue
        token = token_at(text, pos)
        if isinstance(token, str):
            return result(pos, token)
        kind, end, m = token
        name = m[1].lower() if kind in ("start", "end") else ""
        if kind == "start" and name in RAW_TEXT:
            close = re.compile(rf"</{name}[{WS}/>]", re.I).search(text, end)
            if not close:
                return result(pos, f"<{name}> without its end tag")
            if not END_TAG.match(text, close.start()):
                return result(close.start(), f"the end tag of <{name}> is not well formed")
            content = text[end:close.start()]
            if name == "script" and "<!--" in content and re.search(rf"<script[{WS}/>]", content[content.find("<!--"):], re.I):
                return result(pos, "<!-- and then <script inside a script, which a browser does not end at the first </script>")
            end = END_TAG.match(text, close.start()).end()
        if noscript_end is not None and end > noscript_end and not (kind == "end" and name == "noscript"):
            return result(pos, "a </noscript> inside a comment, a tag or raw text, where a browser with scripting ends the <noscript>")
        if kind in ("comment", "doctype"):
            if kind == "doctype" and not hidden:
                out.append(text[pos:end])
            pos = end
            continue
        if kind == "end":
            if not stack or stack[-1].name != name:
                return result(pos, f"</{name}> while " + (f"<{stack[-1].name}> is open" if stack else "nothing is open"))
            element = stack.pop()
            tally(element)
            if not hidden:
                out.append(text[pos:end])
            hidden -= element.removed
            closed = closed or name in ("body", "html")
            noscript_end = None if name == "noscript" else noscript_end
            pos = end
            continue
        if why := misplaced(name, stack, seen, started, closed):
            return result(pos, why)
        if name == "noscript":
            close = re.compile(rf"</noscript[{WS}/>]", re.I).search(text, end)
            if not close:
                return result(pos, "<noscript> without its end tag")
            noscript_end = close.start()
        attrs = [(a[1].lower(), (a[2] or "")[1:-1] if (a[2] or "")[:1] in ("'", '"') else a[2] or "") for a in ATTR.finditer(m[2])]
        ident = [(key, decoded(value)) for key, value in attrs if key in ("class", "id")]
        if any(value is None for _, value in ident):
            return result(pos, "a & in a class or id that is not a complete character reference")
        foreign = name in ("svg", "math") or bool(stack and stack[-1].foreign)
        self_closed = m[3] == "/"
        if self_closed and name not in VOID and not foreign:
            return result(pos, f"<{name}/>, which a browser reads as an open tag")
        strip = should_strip(name, ident, extra)
        removed += strip
        if strip and not hidden and any(DATE_WORD in value.lower() for _, value in ident):
            drop_name_before_date()
        started = True
        if name in ("html", "head", "body"):
            seen.add(name)
        if name == "form":
            for element in stack:
                element.has_form = True
        label = f'<{name} class="{" ".join(v for k, v in ident if k == "class")}" id="{" ".join(v for k, v in ident if k == "id")}">'
        flagged = name == "form" or any(word in value.lower() for _, value in ident for word in PROBE_WORDS)
        if not (hidden or strip):
            out.append(text[pos:end])
            href = next((value for key, value in attrs if key == "href"), None)
            if name == "a" and href:
                links.append(html.unescape(href))
        if name in RAW_TEXT or name in VOID or self_closed:
            if flagged:
                survey[label] += 1
        else:
            if len(stack) >= MAX_DEPTH:
                return result(pos, f"more than {MAX_DEPTH} elements open at once")
            element = Open(name, strip, name in TEXT_ONLY or (strip and name in FORMATTING), foreign, label, flagged)
            element.block = stack[-1].block if stack and name in NAME_INLINE else element
            stack.append(element)
            hidden += strip
        pos = end
    if bad:
        return result(len(text), "a control character")
    return result(len(text), f"<{stack[-1].name}> is left open at the end" if stack else None)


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


RECORD_TYPES = {"url": (str,), "status": (int,), "time": (str,), "bytes": (int,), "sha256": (str, type(None)),
                "file": (str, type(None)), "removed": (int,), "to_end": (bool,), "cut": (list, type(None))}
# Lines written before names were counted lack it; every line written now holds it.
OPTIONAL_RECORD_TYPES = {"names_removed": (int,), "names_unsure": (int,)}
EVENT_FIELDS = {"stop": 3, "clear-stop": 4, "crawl-delay": 3, "slow-wait": 3, "probe": 3, "redirect": 4}


def is_record(r) -> bool:
    """An index line exactly as Crawler.record writes it."""
    if not (isinstance(r, dict) and RECORD_TYPES.keys() <= r.keys() <= RECORD_TYPES.keys() | OPTIONAL_RECORD_TYPES.keys()
            and all(type(r[k]) in types for k, types in {**RECORD_TYPES, **OPTIONAL_RECORD_TYPES}.items() if k in r)
            and r.get("names_removed", 0) >= 0 and r.get("names_unsure", 0) >= 0):
        return False
    saved, cut = r["status"] == 200, r["cut"]
    return (canonical(r["url"], r["url"]) == r["url"] and parses_as_time(r["time"]) and r["bytes"] >= 0
            and r["removed"] >= 0 and r["file"] == (page_file(r["url"]) if saved else None)
            and bool(re.fullmatch("[0-9a-f]{64}", r["sha256"] or "")) == saved and (saved or not (r["removed"] or r["to_end"]))
            and r["to_end"] == (cut is not None)
            and (cut is None or (len(cut) == 2 and type(cut[0]) is int and cut[0] >= 0 and type(cut[1]) is str)))


def take_lock(path: Path):
    """None when another run holds it. The lock is an empty plain file, as this tool makes it."""
    try:
        path.parent.mkdir(parents=True, exist_ok=True)
    except OSError as e:
        raise ConfigError(f"{path.parent} cannot be made into a directory for the lock ({e.strerror}); move it away") from e
    try:
        fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_NOFOLLOW | os.O_NONBLOCK, 0o644)
    except OSError as e:
        raise ConfigError(f"{path} cannot be opened as a plain file ({e.strerror}); move it away") from e
    handle = os.fdopen(fd, "w")
    info = os.fstat(fd)
    if not stat.S_ISREG(info.st_mode) or info.st_size:
        handle.close()
        raise ConfigError(f"{path} is not the empty file this tool makes; move it away")
    try:
        fcntl.flock(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except OSError:
        handle.close()
        return None
    return handle


def host_lock_path(origin: str, hooks: Hooks | None) -> Path:
    """One run per host on this machine, whatever its data directory, the spelling of its address or
    the TMPDIR: one fixed directory under the home directory, one file per host and port."""
    key = host_key(origin)
    if key is None:
        raise ConfigError(f"{origin!r} is not an http(s) address with a host")
    try:
        folder = hooks.lock_dir if hooks and hooks.lock_dir else Path.home() / HOST_LOCK_DIR
    except RuntimeError as e:
        raise ConfigError(f"the home directory is not known, so the host lock has no place: {e}") from e
    return folder / f"{hashlib.sha1(key.encode()).hexdigest()[:16]}.lock"


@dataclass
class Carried:
    crawl_delay: float = 0.0
    slow_wait: float = 0.0
    top_irregular: bool = False


class Store:
    """The data directory. Append-only index and logs. Every file the tool reads back must parse as
    the tool wrote it, or the run stops."""

    def __init__(self, root: Path, clock: Clock):
        self.root, self.clock = root, clock
        self.index_path, self.log_path = root / "index.jsonl", root / "requests.log"
        self.events_path, self.stop_path = root / "events.log", root / "stop.json"

    def check_files(self) -> None:
        """Every file of the data directory is a plain file and pages/ a plain directory of plain
        files. Anything else (a directory, a link) is refused before the tool opens it."""
        def plain(path: Path, test) -> bool:
            return not os.path.lexists(path) or test(os.lstat(path).st_mode)

        pages = self.root / "pages"
        wrong = [p for p in (self.root, pages, self.root / "text") if not plain(p, stat.S_ISDIR)]
        wrong += [self.root / name for name in DATA_FILES if not plain(self.root / name, stat.S_ISREG)]
        if not wrong and pages.exists():
            wrong = [pages / e.name for e in os.scandir(pages) if not plain(pages / e.name, stat.S_ISREG)]
        if wrong:
            raise ConfigError(f"{wrong[0]} is not what this tool writes there (a plain file, or the folder pages/); move it away")

    def check_pages(self, records: list[dict]) -> None:
        """The index accounts for every file under pages/."""
        pages = self.root / "pages"
        present = {f"pages/{e.name}" for e in os.scandir(pages)} if pages.exists() else set()
        listed = {r["file"] for r in records if r["file"]}
        # A page's `.new` file is restrip's own, left by an interruption; the next restrip settles it (see settle_new).
        if extra := present - listed - {f + NEW for f in listed}:
            raise Stop(f"pages/ holds {len(extra)} files the index does not list, {min(extra)} first; move them away, then clear-stop")

    def save_robots(self, body: bytes) -> None:
        """The last robots.txt read, so that status judges the frontier as the run does."""
        (self.root / "robots.txt").write_bytes(body)

    def saved_robots(self) -> Robots | None:
        path = self.root / "robots.txt"
        if not path.exists():
            return None
        try:
            return parse_robots(decode_robots(path.read_bytes()))
        except ValueError as e:
            raise Stop(f"robots.txt in the data directory is not usable ({e}); move it away") from e

    def stamp(self, ts: float | None = None) -> str:
        return datetime.fromtimestamp(self.clock.time() if ts is None else ts).astimezone().isoformat(timespec="milliseconds")

    def replace_index(self, records: list[dict]) -> None:
        """The index with these lines, all at once: a run that stops half way leaves the old file or the new one."""
        tmp = self.index_path.with_name(self.index_path.name + ".part")
        with open(tmp, "w", encoding="utf-8") as f:
            f.write("".join(json.dumps(r) + "\n" for r in records))
            f.flush()
            os.fsync(f.fileno())
        os.replace(tmp, self.index_path)

    def append(self, path: Path, line: str) -> None:
        self.root.mkdir(parents=True, exist_ok=True)
        with open(path, "a", encoding="utf-8") as f:
            f.write(line + "\n")
            f.flush()
            os.fsync(f.fileno())

    def lines(self, path: Path) -> list[str]:
        """The lines of a file this tool appends to. One that does not end in a newline was cut short."""
        if not path.exists():
            return []
        try:
            text = path.read_text(encoding="utf-8")
        except (OSError, ValueError) as e:
            raise Stop(f"{path.name} cannot be read ({e}); move it away, then clear-stop") from e
        if text and not text.endswith("\n"):
            raise Stop(f"{path.name}: the last line is cut short; mend or move the file, then clear-stop")
        return text.split("\n")[:-1]

    def not_as_written(self, path: Path, n: int) -> Stop:
        return Stop(f"{path.name} line {n} is not as this tool writes it; mend or move the file, then clear-stop")

    def records(self) -> list[dict]:
        records = []
        for n, line in enumerate(self.lines(self.index_path), 1):
            try:
                record = json.loads(line)
            except ValueError:
                record = None
            if not is_record(record):
                raise self.not_as_written(self.index_path, n)
            records.append(record)
        return records

    def carried(self) -> Carried:
        """What the last runs left for the next one: the Crawl-delay in force at the end of the last run that
        read robots.txt, the wait after a slow last response, and whether the last probe found the top page irregular."""
        found = Carried()
        for n, line in enumerate(self.lines(self.events_path), 1):
            fields = line.split("\t")
            if not (parses_as_time(fields[0]) and len(fields) == EVENT_FIELDS.get(fields[1] if len(fields) > 1 else "", 0)):
                raise self.not_as_written(self.events_path, n)
            if fields[1] == "crawl-delay":
                found.crawl_delay = seconds(fields[2], "events.log carries Crawl-delay")
            elif fields[1] == "slow-wait":
                found.slow_wait = seconds(fields[2], "events.log carries slow-wait")
            elif fields[1] == "probe":
                if fields[2] not in ("regular", "irregular"):
                    raise self.not_as_written(self.events_path, n)
                found.top_irregular = fields[2] == "irregular"
        return found

    def page_bytes(self, path: Path, digest: str) -> bytes | None:
        """The page in this gzip file if its hash is `digest`, else None."""
        try:
            data = gzip.decompress(path.read_bytes())
        except (OSError, EOFError, zlib.error):
            return None
        return data if hashlib.sha256(data).hexdigest() == digest else None

    def read_page(self, record: dict) -> str:
        """The saved page. Between restrip's index write and its rename the new text is still in `<file>.new`, and the index line
        already holds its hash: it is read from there. This reads only; restrip finishes the rename."""
        path = self.root / record["file"]
        for candidate in (path, path.with_name(path.name + NEW)):
            if (data := self.page_bytes(candidate, record["sha256"])) is not None:
                try:
                    return data.decode("utf-8")
                except ValueError:
                    break
        raise Stop(f"{record['file']} is not the page this tool saved for {record['url']}; move it away, then clear-stop")

    def stop_reason(self) -> str | None:
        """None without a stop record. The file's existence is the record; its content is only for the message."""
        if not os.path.lexists(self.stop_path):
            return None
        try:
            record = json.loads(self.stop_path.read_text(encoding="utf-8"))
            return f"{record['time']} {record['reason']}{seen_text(record)}"
        except (OSError, ValueError, TypeError, KeyError) as e:
            return f"its content cannot be read ({type(e).__name__})"

    def refuse_if_stopped(self) -> None:
        if (reason := self.stop_reason()) is not None:
            raise Blocked(f"a stop record exists ({reason})")

    def write_stop(self, reason: str, seen: dict | None = None) -> None:
        """Never replaces a record that is there. `seen` (see Stop) is kept in the record beside the reason."""
        reason = one_line(reason)
        self.root.mkdir(parents=True, exist_ok=True)
        try:
            with open(self.stop_path, "x", encoding="utf-8") as f:
                f.write(json.dumps({"time": self.stamp(), "reason": reason, **(seen or {})}, ensure_ascii=False))
        except FileExistsError:
            pass
        self.append(self.events_path, f"{self.stamp()}\tstop\t{reason}")

    def page_requests_since(self, since: float) -> list[float]:
        """When each page request of the wiki (not robots.txt, not the sitemap) at or after `since` was made, oldest first,
        from requests.log, whichever command made it."""
        times = []
        for n, line in enumerate(self.lines(self.log_path), 1):
            fields = line.split("\t")
            if len(fields) != 6 or not parses_as_time(fields[0]):
                raise self.not_as_written(self.log_path, n)
            if urlsplit(fields[2]).path.startswith(WIKI_PREFIX) and (ts := datetime.fromisoformat(fields[0]).timestamp()) >= since:
                times.append(ts)
        return sorted(times)

    def redirects(self) -> dict[str, str]:
        """Where the last redirect recorded for each URL led (events.log), for the names `get` is asked for again."""
        return {f[2]: f[3] for line in self.lines(self.events_path) if len(f := line.split("\t")) == 4 and f[1] == "redirect"}

    def write_new(self, rel: str, data: bytes) -> None:
        """restrip, step 1 of 3: the new page beside the old one."""
        with open(self.root / (rel + NEW), "wb") as f:
            f.write(gzip.compress(data, mtime=0))
            f.flush()
            os.fsync(f.fileno())

    def finish_new(self, rel: str) -> None:
        """restrip, step 3 of 3: the new page over the old one."""
        os.replace(self.root / (rel + NEW), self.root / rel)

    def settle_new(self, records: list[dict]) -> None:
        """What an interrupted restrip left, settled before the next one starts. A `<file>.new` whose hash is the one the index
        line holds had its index write done, and is renamed into place. Any other leftover `.new` is from before the index write; the
        page it belongs to still matches its line, and the leftover is deleted. One that no line accounts for is left where it is."""
        last = {r["file"]: r for r in records if r["file"]}  # the last line of a URL is the last of its file
        pages = self.root / "pages"
        for e in sorted(os.scandir(pages), key=lambda e: e.name) if pages.exists() else []:
            rel = f"pages/{e.name}"
            if rel.endswith(NEW) and (record := last.get(rel[:-len(NEW)])):
                if self.page_bytes(Path(e.path), record["sha256"]) is not None:
                    self.finish_new(record["file"])
                else:
                    os.unlink(e.path)

    def save_page(self, url: str, data: bytes) -> str:
        rel = page_file(url)
        (self.root / "pages").mkdir(parents=True, exist_ok=True)
        tmp = self.root / (rel + ".part")
        tmp.write_bytes(gzip.compress(data, mtime=0))
        os.replace(tmp, self.root / rel)
        return rel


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


LOOPBACK_ORIGIN = re.compile(r"http://127\.0\.0\.1:([1-9][0-9]{0,4})")


def base_url_allowed(url: str, hooks: Hooks | None) -> bool:
    """The one host this tool serves, in its one spelling; in a test also the fake server on the loopback.
    Any other spelling of an address, so any other lock key, is refused here, before a request or a lock."""
    if url == DEFAULT_BASE:
        return True
    found = LOOPBACK_ORIGIN.fullmatch(url)
    return bool(hooks and found and int(found.group(1)) <= 65535)


def make_config(args, hooks: Hooks | None) -> Config:
    origin = canonical_origin(args.base_url)
    if origin is None or not base_url_allowed(args.base_url, hooks):
        raise ConfigError(f"--base-url must be exactly {DEFAULT_BASE}: this tool serves that one host"
                          + (" (in a test, or http://127.0.0.1:PORT with PORT a plain number from 1 to 65535)" if hooks else ""))
    data_dir = Path(args.data_dir).expanduser().resolve()
    if not (hooks and hooks.any_data_dir):
        try:
            inside = data_dir != SOURCES.resolve() and data_dir.relative_to(SOURCES.resolve()) is not None
        except ValueError:
            inside = False
        if not inside:
            raise ConfigError(f"the data directory must be inside {SOURCES}")
    interval = getattr(args, "interval", DEFAULT_INTERVAL)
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
    return Config(origin, data_dir, interval, contact,
                  max_pages, window, getattr(args, "wait_for_window", False))


def read_seeds(path: Path) -> list[str]:
    try:
        lines = path.read_text(encoding="utf-8").splitlines() if os.path.lexists(path) else []
    except (OSError, ValueError) as e:
        raise Stop(f"seeds.txt cannot be read ({e}); mend it, then clear-stop") from e
    return [line for line in lines if line.strip() and not line.startswith("#")]


def load_strip(root: Path) -> list[tuple[str, str, str]]:
    path = root / "strip.json"
    if not os.path.lexists(path):
        return []
    try:
        selectors = json.loads(path.read_text(encoding="utf-8"))["selectors"]
        if not isinstance(selectors, list) or not all(isinstance(s, str) for s in selectors):
            raise TypeError("selectors is not a list of strings")
        return [parse_selector(s) for s in selectors]
    except (OSError, ValueError, KeyError, TypeError) as e:
        raise Stop(f"strip.json is not usable ({e}); mend it, then clear-stop") from e


# ---- the crawler -------------------------------------------------------------------------------


@dataclass
class Reply:
    status: int
    headers: dict[str, str]
    body: bytes


def element_text(low: str, name: str) -> str | None:
    """What stands between the first <name ...> and the next </name> of a lower-cased page, or None."""
    start = low.find(f"<{name}")
    opened = low.find(">", start) + 1 if start >= 0 else 0
    close = low.find(f"</{name}>", opened) if opened else -1
    return low[opened:close] if close >= 0 else None


class Crawler:
    def __init__(self, cfg: Config, store: Store, hooks: Hooks | None):
        self.cfg, self.store, self.hooks = cfg, store, hooks
        self.clock = hooks.clock if hooks else Clock()
        self.agent = user_agent(cfg.interval, cfg.contact)
        self.robots, self.robots_read = Robots([], 0.0, []), False
        self.carried = store.carried()
        self.delay = max(cfg.interval, self.carried.crawl_delay)  # the last run's Crawl-delay, until robots.txt is read again
        # Every run waits in full before its first request, and a slow last response of the run before
        # makes it a minute.
        self.next_at = self.clock.monotonic() + max(self.delay + self.clock.jitter(), self.carried.slow_wait)
        self.last_slow = self.carried.slow_wait > 0
        self.slow_streak = self.page_requests = self.misses = self.saved = 0
        self.cut_reasons: Counter[str] = Counter()  # why the pages saved in this run were cut
        self.extra = load_strip(store.root)
        # Every file is read before the first request, so a broken one stops the run before it starts.
        self.records = store.records()
        store.check_pages(self.records)
        self.current = {r["url"]: r for r in self.records}  # the last line of each URL: `get --refresh` writes a second one
        self.known_links = [(r["url"], href) for r in self.current.values() if r["file"]
                            for href in strip_html(store.read_page(r), []).links]
        self.daily_cap = False
        self.seeds = read_seeds(store.root / "seeds.txt")
        self.queue: deque[str] = deque()
        self.queued: set[str] = set()
        self.done = {r["url"] for r in self.records}

    # -- one request, with every rule that applies to all requests --

    def get(self, url: str, kind: str) -> Reply:
        """The only place a connection is opened. In order: robots, form and host, stop record, pace, log."""
        parts = urlsplit(url)
        if kind != "robots" and not self.robots_read:  # the robots.txt request has no rules to obey yet
            raise Stop(f"robots.txt has not been read; not requesting {url}")
        if not self.eligible(url, kind):
            raise Stop(f"{url} is not a URL this tool requests on {self.cfg.origin}")
        if self.hooks and self.hooks.loopback_only and parts.hostname != "127.0.0.1":
            raise Stop(f"test mode refuses the host {parts.hostname}")
        self.store.refuse_if_stopped()
        if kind == "page" and self.cfg.max_pages is not None and self.page_requests >= self.cfg.max_pages:
            raise Done(f"--max-pages {self.cfg.max_pages} reached")
        if kind == "page" and self.daily_cap and len(self.recent_page_requests()) >= GET_MAX_PER_DAY:
            raise Done(f"{GET_MAX_PER_DAY} page requests in 24 hours reached")
        wait = self.next_at - self.clock.monotonic()
        if wait > 0:
            self.clock.sleep(wait)
        self.store.refuse_if_stopped()  # one may have been written while this run waited
        if not in_window(self.cfg.window, self.clock.time()):
            raise Done("the time window closed")
        self.page_requests += kind == "page"
        connect = http.client.HTTPSConnection if parts.scheme == "https" else http.client.HTTPConnection
        started, stamp = self.clock.monotonic(), self.store.stamp()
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
        ended = self.clock.monotonic()
        self.store.append(self.store.log_path, "\t".join(
            [stamp, "GET", url, str(status), str(round((ended - started) * 1000)), str(len(body))]))
        slow = ended - started > SLOW_SECONDS
        self.slow_streak = self.slow_streak + 1 if slow else 0
        if slow != self.last_slow:  # the next run carries the wait of this run's last response
            self.store.append(self.store.events_path, f"{self.store.stamp()}\tslow-wait\t{SLOW_WAIT if slow else 0.0!r}")
            self.last_slow = slow
        pause = max(self.delay + self.clock.jitter(), SLOW_WAIT if slow else 0)
        self.next_at = ended + pause
        if error:
            raise Stop(f"network error {error} for {url}")
        if self.slow_streak >= 2:
            raise Stop(f"two slow responses (over {SLOW_SECONDS:g} s) in a row at {url}")
        return self.check(Reply(status, reply_headers, body), url, kind)

    @staticmethod
    def seen(reply: Reply) -> dict:
        """What a refusal records of the response: the status and two headers, printable ASCII, at most SEEN_MAX characters."""
        def kept(name: str) -> str | None:
            value = reply.headers.get(name)
            return None if value is None else "".join(c if " " <= c <= "~" else "?" for c in value)[:SEEN_MAX]
        return {"status": reply.status, "cf_mitigated": kept("cf-mitigated"), "retry_after": kept("retry-after")}

    def check(self, reply: Reply, url: str, kind: str) -> Reply:
        if "cf-mitigated" in reply.headers:
            raise Stop(f"cf-mitigated header at {url}", self.seen(reply))
        ok = {"robots": (200,), "sitemap": (200,), "page": (200, 404, 410, *REDIRECTS)}[kind]
        if reply.status not in ok:
            raise Stop(f"status {reply.status} for {url}", self.seen(reply))
        if len(reply.body) > MAX_BODY:
            raise Stop(f"body over {MAX_BODY} bytes at {url}", self.seen(reply))
        if reply.status != 200:
            return reply
        ctype = reply.headers.get("content-type", "").lower()
        wanted = {"robots": "text/plain", "sitemap": "xml", "page": "text/html"}[kind]
        if wanted not in ctype and not (kind == "robots" and "html" not in ctype):
            raise Stop(f"content type {ctype or 'missing'} at {url}", self.seen(reply))
        if self.is_challenge(reply):
            raise Stop(f"challenge or maintenance screen at {url}", self.seen(reply))
        return reply

    def is_challenge(self, reply: Reply) -> bool:
        """The words are looked for in the first CHALLENGE_SCAN characters only, with no search that
        can run over the same stretch again and again."""
        low = self.text(reply)[:CHALLENGE_SCAN].lower()
        shown = [re.sub(r"<[^<>]*>", "", part) for name in ("title", "h1") if (part := element_text(low, name)) is not None]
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
            robots = parse_robots(decode_robots(reply.body))
        except ValueError as e:
            raise Stop(f"robots.txt is not usable: {e}") from e
        self.robots, self.robots_read = robots, True
        self.store.save_robots(reply.body)
        self.store.append(self.store.events_path, f"{self.store.stamp()}\tcrawl-delay\t{robots.crawl_delay!r}")
        self.delay = max(self.cfg.interval, robots.crawl_delay)
        self.next_at = max(self.next_at, self.clock.monotonic() + self.delay + self.clock.jitter())

    def eligible(self, url: str, kind: str = "page") -> bool:
        """The judgement of a URL in its canonical form: the one form, this host, no query, robots.txt,
        and for a page the wiki's prefix and the exclusions."""
        parts = urlsplit(url)
        if canonical(url, url) != url or f"{parts.scheme}://{parts.netloc}" != self.cfg.origin or "?" in url:
            return False
        if kind == "robots":
            return parts.path == "/robots.txt"
        if not self.robots.allows(parts.path):
            return False
        return kind == "sitemap" or (parts.path.startswith(WIKI_PREFIX) and not excluded(url))

    def link(self, href: str, page_url: str) -> str | None:
        url = canonical(href, page_url)
        return url if url and self.eligible(url) else None

    def admit(self, href: str, page_url: str) -> None:
        url = self.link(href, page_url)
        if url and url not in self.queued and url not in self.done:
            self.queued.add(url)
            self.queue.append(url)

    def build_frontier(self) -> None:
        top = self.cfg.origin + WIKI_PREFIX
        for href in [top, *self.seeds]:
            self.admit(href, top)
        for page_url, href in self.known_links:
            self.admit(href, page_url)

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

    def recent_page_requests(self) -> list[float]:
        """When each page request of the last 24 hours was made, oldest first: from requests.log, or from the index
        when that holds more, so that a log that was removed does not read as a day without requests."""
        since = self.clock.time() - DAY
        indexed = sorted(ts for r in self.store.records() if (ts := datetime.fromisoformat(r["time"]).timestamp()) >= since)
        return max(self.store.page_requests_since(since), indexed, key=len)

    def recorded_answer(self, record: dict, redirects: dict[str, str]) -> str:
        """What `get` prints for a name whose last answer was a 404, a 410 or a redirect, without a request."""
        url, note = record["url"], f"recorded {record['time']}, no request"
        if record["status"] not in REDIRECTS:
            return f"{record['status']}: {url} ({note})"
        target = redirects.get(url)
        final = self.current.get(target) if target else None
        if final and final["file"]:
            return f"already saved: {self.store.root / final['file']} (the page {url} redirects to; {note})"
        if final:
            return f"{final['status']}: {target} (the page {url} redirects to; {note})"
        return f"redirected: {url} to {target or 'a place not recorded'} ({note})"

    def get_pages(self, urls: list[str], refresh: bool) -> None:
        """The named pages and nothing else: no link is followed, the frontier is not touched, no time window.
        Everything that can refuse the run does so before the first request."""
        now, todo, redirects = self.clock.time(), [], self.store.redirects()
        for url in dict.fromkeys(urls):
            saved = self.current.get(url)
            age = now - datetime.fromisoformat(saved["time"]).timestamp() if saved else 0.0
            if not saved or (not saved["file"] and refresh and age >= GET_REFRESH_DAYS * DAY):
                todo.append(url)
                continue
            if not saved["file"]:  # a 404, a 410 or a redirect: asked again only by --refresh once the record is a week old
                print(self.recorded_answer(saved, redirects))
                continue
            if refresh and age < GET_REFRESH_DAYS * DAY:
                raise ConfigError(f"{url} was saved {age / DAY:.1f} days ago; --refresh needs a copy at least {GET_REFRESH_DAYS} days old")
            if refresh:
                todo.append(url)
            else:
                print(f"already saved: {self.store.root / saved['file']}")
        recent = self.recent_page_requests()
        if todo and len(recent) + len(todo) > GET_MAX_PER_DAY:
            free = recent[len(recent) + len(todo) - GET_MAX_PER_DAY - 1] + DAY
            raise ConfigError(f"{len(recent)} page requests in the last 24 hours, and {len(todo)} more would pass the limit of "
                              f"{GET_MAX_PER_DAY}; this run is allowed from {self.store.stamp(free)}")
        if todo:
            self.daily_cap = True
            self.load_robots()
            for url in todo:
                if self.eligible(url):
                    print(self.fetch_one(url, links=False))
                else:
                    print(f"not requested: robots.txt does not allow {url}")
        raise Done("the named pages are handled")

    def record(self, url: str, status: int, size: int, stripped: Stripped | None = None, file: str | None = None) -> None:
        digest = hashlib.sha256(stripped.text.encode()).hexdigest() if stripped else None
        self.store.append(self.store.index_path, json.dumps(
            {"url": url, "status": status, "time": self.store.stamp(), "bytes": size, "sha256": digest, "file": file,
             "removed": stripped.removed if stripped else 0, "to_end": bool(stripped and stripped.to_end),
             "cut": list(stripped.cut) if stripped and stripped.cut else None,
             "names_removed": stripped.names_removed if stripped else 0,
             "names_unsure": stripped.names_unsure if stripped else 0}))
        self.done.add(url)

    def follow(self, url: str) -> tuple[str, Reply] | None:
        reply = self.get(url, "page")
        if reply.status not in REDIRECTS:
            return url, reply
        target = self.link(reply.headers.get("location", ""), url)
        if target is None:
            raise Stop(f"redirect from {url} to a place we do not fetch")
        self.record(url, reply.status, 0)
        self.store.append(self.store.events_path, f"{self.store.stamp()}\tredirect\t{url}\t{target}")
        if target in self.done:
            return None
        reply = self.get(target, "page")
        if reply.status in REDIRECTS:
            raise Stop(f"second redirect at {target}")
        return target, reply

    def fetch_one(self, url: str, links: bool = True) -> str:
        """Fetch and save one page; the line `get` prints for it. With links=False the page's links are not admitted."""
        if (got := self.follow(url)) is None:
            return f"redirected: {url}; the target is already recorded"
        url, reply = got
        if reply.status in (404, 410):
            self.record(url, reply.status, len(reply.body))
            self.misses += 1
            if self.misses >= 3:
                raise Stop("three 404 or 410 answers in a row")
            return f"{reply.status}: {url}"
        self.misses = 0
        stripped = strip_html(self.text(reply), self.extra)
        rel = self.store.save_page(url, stripped.text.encode())
        self.record(url, 200, len(reply.body), stripped, rel)
        self.saved += 1
        if stripped.cut:
            self.cut_reasons[stripped.cut[1]] += 1
        self.stop_if_most_pages_are_cut()
        if links:
            for href in stripped.links:
                self.admit(href, url)
        names = (f", {stripped.names_removed} names removed" if stripped.names_removed else "") + (
            f", {stripped.names_unsure} dates removed with the text before them kept (names_unsure)" if stripped.names_unsure else "")
        return (f"saved: {self.store.root / rel} {len(reply.body)} bytes, {stripped.removed} elements removed{names}, "
                + ("whole" if stripped.cut is None else f"cut at byte {stripped.cut[0]} ({stripped.cut[1]})"))

    def most_pages_are_cut(self) -> str | None:
        """Why more than half of the pages saved in this run were cut, or None."""
        cut = sum(self.cut_reasons.values())
        if 2 * cut <= self.saved:
            return None
        reason, count = self.cut_reasons.most_common(1)[0]
        return (f"{cut} of the {self.saved} pages saved in this run were cut at an irregularity; the most common "
                f"reason, {count} pages: {reason}")

    def stop_if_most_pages_are_cut(self) -> None:
        """After the first CUT_CHECK_FIRST pages of a run, and at every CUT_CHECK_EVERY, more than half
        of the pages saved in this run being cut ends it before the rest of the night is spent."""
        if (self.saved == CUT_CHECK_FIRST or self.saved % CUT_CHECK_EVERY == 0) and (why := self.most_pages_are_cut()):
            raise Stop(f"{why}. Send the output of status to the developer before another night")

    def warn_if_most_pages_are_cut(self) -> None:
        """Once at the end of a run that saved at least CUT_CHECK_SHORT pages: a warning only, no stop record."""
        if self.saved >= CUT_CHECK_SHORT and (why := self.most_pages_are_cut()):
            print(f"WARNING: {why}. Send the output of status to the developer before another night", file=sys.stderr)

    # -- probe --

    def sitemap_to_request(self) -> tuple[str | None, str]:
        listed = [u for u in self.robots.sitemaps if u.lower().startswith(self.cfg.origin + "/")]
        if not listed:
            return None, "none listed on this host"
        url = canonical(listed[0], listed[0])
        if url is None or not self.eligible(url, "sitemap"):
            return None, "the listed address has a query or a dot segment, or robots.txt does not allow it"
        return url, ""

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
        page = strip_html(self.text(reply), self.extra)
        found = {c for h in page.links if (c := self.link(h, top))}
        print(f"top page: 200, {len(found)} in-wiki links")
        print("markup: regular" if page.cut is None else
              f"markup: IRREGULAR at byte {page.cut[0]}: {page.cut[1]} (a page is saved only up to its first irregularity)")
        self.store.append(self.store.events_path, f"{self.store.stamp()}\tprobe\t{'regular' if page.cut is None else 'irregular'}")
        if page.cut is not None:
            print("Do not start fetch: send this output to the developer, because pages cut near their start would be saved nearly empty.")
        print(f"removed: {page.removed} elements")
        for label, count in page.survey:
            print(f"  {count} x {label}")


# ---- named pages and readable text ---------------------------------------------------------------


def page_url(origin: str, name: str) -> str:
    """The URL a NAME stands for: a full URL of this wiki, or a page title, percent-encoded under the wiki's prefix. The shape
    rules of `eligible` that need no robots.txt (the origin, the prefix, no query, no `::`, no excluded name) apply here, so a
    name that fails them is refused before any request."""
    name, top = name.strip(), origin + WIKI_PREFIX
    is_url = re.match(r"https?://", name, re.I) is not None
    if not is_url and (not name or "://" in name or any(c in name for c in "?#\\")):
        raise ConfigError(f"{name!r} is not a page title: it is empty, an address that is not http(s), or holds ? # or a backslash")
    url = canonical(name, name) if is_url else canonical(top + _form(name, PATH_SAFE), origin)
    if (url is None or "?" in url or not url.startswith(top) or (url == top and not is_url)
            or excluded(url) or any("::" in form for form in decodings(urlsplit(url).path))):
        raise ConfigError(f"{name!r} is not a page of {origin}{WIKI_PREFIX} that this tool requests (a query, a `::`, a system page or another place)")
    return url


BREAKS = re.compile(r"</?(?:h[1-6]|li|ul|ol|p|div|br|hr|tr|table|thead|tbody|tfoot|caption|dl|dt|dd|pre|blockquote|section|article|"
                    r"header|footer|nav|title|body|html|head)\b[^<>]*>", re.I)
CELL = re.compile(r"<t[dh]\b[^<>]*>", re.I)
NOT_TEXT = re.compile(r"<(script|style)\b[^<>]*>.*?</\1\s*>", re.I | re.S)


def page_text(markup: str) -> str:
    """The readable text of a saved page: tags, scripts and styles dropped; headings, list items, paragraphs and table rows on lines
    of their own, the cells of a row on one line, divided by ' | '."""
    markup = BREAKS.sub("\n", CELL.sub("\0", " ".join(NOT_TEXT.sub("", markup).split())))
    lines = []
    for raw in re.sub(r"<[^<>]*>", "", markup).split("\n"):
        head, *cells = [" ".join(html.unescape(c).split()) for c in raw.split("\0")]
        while cells and not cells[-1]:
            cells.pop()
        if line := " | ".join([head, *cells] if head else cells) if cells else head:
            lines.append(line)
    return "\n".join(lines) + ("\n" if lines else "")


def text_name(url: str) -> str:
    title = re.sub(r"[^\w.-]+", "_", unquote(urlsplit(url).path[len(WIKI_PREFIX):])).strip("._")[:60] or "page"
    return f"{title}-{hashlib.sha1(url.encode()).hexdigest()[:8]}.txt"


# ---- commands ----------------------------------------------------------------------------------


def cmd_text(store: Store, urls: list[str]) -> int:
    """No request, no lock, no stop record read: the saved copy only."""
    try:
        current = {r["url"]: r for r in store.records()}
        failed = False
        for url in dict.fromkeys(urls):
            record = current.get(url)
            if not (record and record["file"]):
                print(f"error: {url} is not saved; get it first", file=sys.stderr)
                failed = True
                continue
            text = page_text(store.read_page(record))
            folder = store.root / "text"
            folder.mkdir(exist_ok=True)
            (folder / text_name(url)).write_text(text, encoding="utf-8")
            print(f"{folder / text_name(url)}\t{len(text)} characters")
    except Stop as e:
        print(f"error: {e}", file=sys.stderr)
        return 2
    return 2 if failed else 0

def restripped(record: dict, text: str, extra) -> Stripped | str:
    """A saved page stripped again by the current rules, or why it stays as saved. A page that was cut keeps its cut: what the
    stripper meets at the end of the saved text is not a new irregularity, the page just ends there."""
    again = strip_html(text, extra)
    if again.cut is None or (record["to_end"] and again.cut[1].endswith("is left open at the end")):
        return again
    return f"the current rules find an irregularity in it ({one_line(again.cut[1])[:60]})"


def cmd_restrip(store: Store) -> int:
    """No request, no host lock, no stop record read: the saved copies only. Each page is stripped again by the current rules; one
    that changes is written back in three steps (the new page as `<file>.new`; the index line, the last for its URL, in place so
    that its time stays, with the new hash and the counters added to; the rename over the old page), and an interruption between
    two of them is settled at the start of the next run (Store.settle_new). The lock of the data directory keeps a running fetch from appending while the index is replaced."""
    try:
        lock = take_lock(store.root / "run.lock")
    except ConfigError as e:
        print(f"error: {e}", file=sys.stderr)
        return 2
    if lock is None:
        print("refused: another run holds the lock of this data directory", file=sys.stderr)
        return 4
    changed = kept = 0
    try:
        records = store.records()
        store.settle_new(records)
        extra = load_strip(store.root)
        last = {r["url"]: n for n, r in enumerate(records)}
        saved = [n for n in last.values() if records[n]["file"]]
        for n in saved:
            record = records[n]
            text = store.read_page(record)
            again = restripped(record, text, extra)
            if isinstance(again, str):
                print(f"kept as saved: {record['url']}: {again}", file=sys.stderr)
                kept += 1
                continue
            if again.text == text:
                continue
            data = again.text.encode()
            store.write_new(record["file"], data)
            records[n] = {**record, "sha256": hashlib.sha256(data).hexdigest(), "removed": record["removed"] + again.removed,
                          "names_removed": record.get("names_removed", 0) + again.names_removed,
                          "names_unsure": record.get("names_unsure", 0) + again.names_unsure}
            store.replace_index(records)
            store.finish_new(record["file"])
            print(f"changed: {store.root / record['file']}, {again.removed} elements and {again.names_removed} names removed")
            changed += 1
        print(f"{changed} of {len(saved)} saved pages changed")
    except Stop as e:
        print(f"error: {e}", file=sys.stderr)
        return 2
    finally:
        lock.close()
    return 2 if kept else 0


def cmd_status(cfg: Config, store: Store, sample: int, hooks: Hooks | None) -> int:
    try:
        crawler = Crawler(cfg, store, hooks)
        robots = store.saved_robots()
    except Stop as e:
        print(f"error: {e}", file=sys.stderr)
        return 2
    crawler.robots = robots or crawler.robots
    crawler.build_frontier()
    saved = [r for r in crawler.current.values() if r["file"]]
    cut = [r for r in saved if r["to_end"]]
    listing = store.root / "cut-pages.tsv"
    if cut:
        listing.write_text("".join(f"{r['url']}\t{one_line(r['cut'][1])}\t{r['cut'][0]}\n" for r in cut), encoding="utf-8")
    counts = Counter("saved" if r["file"] else str(r["status"]) for r in crawler.current.values())
    print("index: " + (", ".join(f"{k} {v}" for k, v in sorted(counts.items())) or "empty"))
    print(f"stripper: {sum(r['removed'] for r in saved)} elements removed; "
          f"{len(cut)} of {len(saved)} pages cut at an irregularity (to_end)")
    for why, count in Counter(r["cut"][1] for r in cut).most_common():
        print(f"  {count} x {why}")
    print(f"comment names: {sum(r.get('names_removed', 0) for r in saved)} removed with their dates")
    unsure = [r for r in saved if r.get("names_unsure", 0)]
    print(f"names_unsure: {sum(r['names_unsure'] for r in unsure)} dates removed with the text before them kept, in {len(unsure)} pages"
          + (" (read those pages by hand): " + ", ".join(r["file"] for r in unsure[:5]) if unsure else ""))
    print(f"cut pages: {len(cut)}" + (f", listed with the reason and the byte offset in {listing}" if cut else ""))
    print(f"frontier: {len(crawler.queue)}" + ("" if robots else " (no run has read robots.txt yet, so its rules are not applied)"))
    print("stop record: " + (store.stop_reason() or "none"))
    for record in ([*cut, *(r for r in saved if not r["to_end"])])[:sample]:
        print(f"  {store.root / record['file']}")
    return 0


def cmd_clear_stop(store: Store, reason: str) -> int:
    if (was := store.stop_reason()) is None:
        print("no stop record", file=sys.stderr)
        return 2
    store.append(store.events_path, f"{store.stamp()}\tclear-stop\t{one_line(reason)}\t(was: {one_line(was)})")
    store.stop_path.unlink()
    print("stop record removed")
    return 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = parser.add_subparsers(dest="cmd", required=True)
    for name in ("probe", "fetch", "get", "text", "restrip", "status", "clear-stop"):
        p = sub.add_parser(name)
        p.add_argument("--base-url", default=DEFAULT_BASE)
        p.add_argument("--data-dir", default=str(SOURCES / "wiki-jp-crawl"))
        if name in ("get", "text"):
            p.add_argument("names", nargs="+", metavar="NAME", help="a page title, or a full URL of this wiki"
                           + (f"; at most {GET_MAX_PER_RUN}" if name == "get" else ""))
        if name == "get":
            p.add_argument("--refresh", action="store_true",
                           help=f"fetch a saved page again; only when the saved copy is at least {GET_REFRESH_DAYS} days old")
        if name in ("probe", "fetch", "get"):
            p.add_argument("--interval", type=float, default=DEFAULT_INTERVAL, help=f"seconds, at least {MIN_INTERVAL:g}")
            p.add_argument("--contact", default="", help="your own text, appended to the User-Agent")
        if name == "fetch":
            p.add_argument("--max-pages", type=int, default=DEFAULT_MAX_PAGES)
            p.add_argument("--window", default=DEFAULT_WINDOW, help="HH:MM-HH:MM local time, or any")
            p.add_argument("--wait-for-window", action="store_true")
            p.add_argument("--accept-cut-pages", action="store_true",
                           help="start although the last probe found the top page irregular, so that pages will be saved cut")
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
        store = Store(cfg.data_dir, clock)
        store.check_files()
        urls = [page_url(cfg.origin, name) for name in getattr(args, "names", [])]
        if args.cmd == "get" and len(args.names) > GET_MAX_PER_RUN:
            raise ConfigError(f"get takes at most {GET_MAX_PER_RUN} names in one run, not {len(args.names)}")
        if args.cmd == "text":
            return cmd_text(store, urls)
        if args.cmd == "restrip":
            return cmd_restrip(store)
        if args.cmd == "clear-stop":
            return cmd_clear_stop(store, args.reason)
        if args.cmd == "status":
            return cmd_status(cfg, store, args.sample, hooks)
        locks = [take_lock(store.root / "run.lock")]
        if locks[0]:
            try:
                locks.append(take_lock(host_lock_path(cfg.origin, hooks)))
            except ConfigError:
                locks[0].close()
                raise
    except ConfigError as e:
        print(f"error: {e}", file=sys.stderr)
        return 2
    if None in locks:
        for held in filter(None, locks):
            held.close()
        print("refused: another run holds the lock of this data directory or of this host", file=sys.stderr)
        return 4
    crawler = None
    try:
        store.refuse_if_stopped()  # first, before any file is read: a run that just ended may have written one
        crawler = Crawler(cfg, store, hooks)
        if args.cmd == "fetch" and crawler.carried.top_irregular and not args.accept_cut_pages:
            raise ConfigError("the last probe found the top page irregular, so fetch would save almost empty pages: do not start it. "
                              "Send the output of probe to the developer. To start anyway, with pages saved cut, pass --accept-cut-pages")
        if args.cmd == "fetch":
            crawler.fetch()
        elif args.cmd == "get":
            crawler.get_pages(urls, args.refresh)
        else:
            crawler.probe()
        return 0
    except ConfigError as e:
        print(f"error: {e}", file=sys.stderr)
        return 2
    except Blocked as e:
        print(f"refused: {e}. Read it; clear-stop is for the human.", file=sys.stderr)
        return 3
    except Done as e:
        print(f"done: {e}; saved {crawler.saved} pages")
        crawler.warn_if_most_pages_are_cut()
        return 0
    except Stop as e:
        store.write_stop(str(e), e.seen)
        print(f"STOPPED: {e}{seen_text(e.seen)}", file=sys.stderr)
        return 1
    finally:
        for held in locks:
            held.close()


if __name__ == "__main__":
    sys.exit(main())
