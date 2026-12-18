#!/usr/bin/env -S uv run
# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Tests for the polite crawler against a fake wiki on 127.0.0.1. No other host is ever contacted."""

from __future__ import annotations

import ast
import contextlib
import fcntl
import gzip
import hashlib
import io
import json
import os
import random
import re
import socket
import socketserver
import sys
import tempfile
import threading
import time
import unittest
from dataclasses import dataclass, field
from datetime import datetime
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path
from unittest import mock
from urllib.parse import quote, urlsplit


def no_real_sleep(seconds):
    raise AssertionError(f"a real sleep of {seconds} s in a test")


_real_create_connection, _real_getaddrinfo = socket.create_connection, socket.getaddrinfo
_real_connect, _real_connect_ex, _real_sendto = socket.socket.connect, socket.socket.connect_ex, socket.socket.sendto
_real_gethostbyname, _real_gethostbyname_ex = socket.gethostbyname, socket.gethostbyname_ex
# Every call the tests guard, as the README names them: the README's sentence is checked against this list.
GUARDED = ("time.sleep", "socket.create_connection", "socket.socket.connect", "socket.socket.connect_ex", "socket.socket.sendto",
           "socket.getaddrinfo", "socket.gethostbyname", "socket.gethostbyname_ex", "socket.gethostbyaddr", "socket.getnameinfo")


def resolve(dotted: str):
    obj = sys.modules[dotted.split(".")[0]]
    for part in dotted.split(".")[1:]:
        obj = getattr(obj, part)
    return obj


ORIGINALS = {name: resolve(name) for name in GUARDED}


def loopback_only(address, *args, **kwargs):
    if address[0] != "127.0.0.1":
        raise AssertionError(f"a connection to {address[0]} in a test")
    return _real_create_connection(address, *args, **kwargs)


def loopback_lookup_only(host, *args, **kwargs):
    if host != "127.0.0.1":
        raise AssertionError(f"a name lookup of {host} in a test")
    return _real_getaddrinfo(host, *args, **kwargs)


def loopback_name_only(real):
    def lookup(host, *args, **kwargs):
        if host != "127.0.0.1":
            raise AssertionError(f"a name lookup of {host} in a test")
        return real(host, *args, **kwargs)
    return lookup


def no_reverse_lookup(*args, **kwargs):
    raise AssertionError(f"a reverse name lookup of {args} in a test")


def guarded(real):
    def connect(sock, address):
        if sock.family in (socket.AF_INET, socket.AF_INET6) and address[0] != "127.0.0.1":
            raise AssertionError(f"a socket connect to {address[0]} in a test")
        return real(sock, address)
    return connect


def guarded_sendto(real):
    def sendto(sock, data, *rest):
        if sock.family in (socket.AF_INET, socket.AF_INET6) and rest[-1][0] != "127.0.0.1":
            raise AssertionError(f"a sendto to {rest[-1][0]} in a test")
        return real(sock, data, *rest)
    return sendto


# Once, at import, for the whole module: no test class, setUp, setUpClass or helper can skip them.
time.sleep = no_real_sleep
socket.create_connection, socket.getaddrinfo = loopback_only, loopback_lookup_only
socket.socket.connect, socket.socket.connect_ex = guarded(_real_connect), guarded(_real_connect_ex)
socket.socket.sendto = guarded_sendto(_real_sendto)
socket.gethostbyname, socket.gethostbyname_ex = loopback_name_only(_real_gethostbyname), loopback_name_only(_real_gethostbyname_ex)
socket.gethostbyaddr = socket.getnameinfo = no_reverse_lookup

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import crawl  # noqa: E402

PREFIX = "/dominiondeck/"
TOP = PREFIX
ROBOTS = "User-agent: *\nDisallow: /*?\nDisallow: /*/::*\nAllow: /common/\nSitemap: {base}/sitemap-index.xml\n"
START = datetime(2026, 12, 19, 2, 0, 0).timestamp()


class FakeClock(crawl.Clock):
    """`t` is the wall clock, `m` the monotonic one. Time passing moves both; `step` moves the wall clock alone."""

    def __init__(self, t: float = START):
        self.t, self.m = t, 1000.0
        self.sleeps: list[float] = []
        self.on_sleep = None  # a callable run while the crawler waits

    def time(self):
        return self.t

    def monotonic(self):
        return self.m

    def advance(self, seconds):
        self.t += seconds
        self.m += seconds

    def step(self, seconds):
        self.t += seconds

    def sleep(self, seconds):
        self.sleeps.append(seconds)
        self.advance(seconds)
        if self.on_sleep:
            self.on_sleep()

    def jitter(self):
        return 1.0


@dataclass
class Page:
    body: str = ""
    status: int = 200
    ctype: str = "text/html; charset=utf-8"
    headers: dict = field(default_factory=dict)
    delay: float = 0
    step: float = 0  # the wall clock steps by this while the page is served
    raw: bytes | None = None  # served in place of body


@dataclass
class Seen:
    t: float
    m: float
    method: str
    path: str
    headers: dict


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def serve(self):
        site = self.server.site
        site.requests.append(Seen(site.clock.time(), site.clock.monotonic(), self.command, self.path, dict(self.headers)))
        page = site.pages.get(self.path) or Page("<html><body>missing</body></html>", 404)
        site.clock.advance(page.delay)
        site.clock.step(page.step)
        body = page.body.encode() if page.raw is None else page.raw
        self.send_response(page.status)
        self.send_header("Content-Type", page.ctype)
        self.send_header("Content-Length", str(len(body)))
        for key, value in page.headers.items():
            self.send_header(key, value)
        self.end_headers()
        self.wfile.write(body)
        site.served[self.path] = len(body)

    do_GET = do_POST = do_HEAD = do_PUT = serve


class LoopbackServer(HTTPServer):
    def server_bind(self):
        """HTTPServer looks up its own name, a reverse lookup that may leave the machine; this one does not."""
        socketserver.TCPServer.server_bind(self)
        self.server_name, self.server_port = "127.0.0.1", self.server_address[1]


class Site:
    def __init__(self, clock):
        self.clock, self.requests, self.pages, self.served = clock, [], {}, {}
        self.server = LoopbackServer(("127.0.0.1", 0), Handler)
        self.server.site = self
        self.base = f"http://127.0.0.1:{self.server.server_address[1]}"
        self.thread = threading.Thread(target=self.server.serve_forever, kwargs={"poll_interval": 0.01}, daemon=True)
        self.thread.start()

    def close(self):
        self.server.shutdown()
        self.server.server_close()
        self.thread.join()

    def paths(self):
        return [r.path for r in self.requests]


def page(*links: str, extra: str = "", title: str = "x") -> Page:
    anchors = "".join(f'<a href="{h}">l</a>' for h in links)
    return Page(f"<html><body><h1>{title}</h1>{anchors}{extra}</body></html>")


def default_pages(site: Site, other: Site) -> dict[str, Page]:
    top_extra = (
        '<div class="Comment-box"><a href="/dominiondeck/SecretFromComment">c</a>'
        '<form action="/dominiondeck/post"><input name="msg"></form></div>'
        '<form action="/dominiondeck/search"><input name="q"></form>'
        '<div id="user-comment">words</div><div id="pcmt_area">p</div>'
        '<div class="sidebar">side</div><p>keep this text</p>'
    )
    top_links = ["/dominiondeck/A", "B", "/dominiondeck/Q?cmd=edit", "/dominiondeck/::cmd/list", "/dominiondeck/Foo/::attach",
                 "/dominiondeck/A%3Fcmd=edit", "/dominiondeck/%3A%3Acmd/list", "/dominiondeck/Foo/%3A%3Aattach",
                 "/dominiondeck/a/../D", "/dominiondeck/%2E%2E/other/", "/dominiondeck/x/%2e/y", "/dominiondeck/./E",
                 "/dominiondeck/:Config", "/dominiondeck/%E3%82%B3%E3%83%A1%E3%83%B3%E3%83%88/Bob",
                 "/dominiondeck/Comments/X", "/other/Page", f"{other.base}/dominiondeck/Z",
                 "/dominiondeck/img/pic.png", "/dominiondeck/A#frag", "mailto:someone@example.com"]
    return {
        "/robots.txt": Page(ROBOTS.format(base=site.base), ctype="text/plain", headers={"Set-Cookie": "k=v"}),
        "/sitemap-index.xml": Page("<sitemapindex><sitemap><loc>https://x/dominiondeck/a.xml</loc></sitemap>"
                                   "<sitemap><loc>https://x/dominiondeck/b.xml</loc></sitemap>"
                                   "<sitemap><loc>https://x/other/c.xml</loc></sitemap></sitemapindex>", ctype="application/xml"),
        TOP: page(*top_links, extra=top_extra, title="top"),
        PREFIX + "A": page("/dominiondeck/C", TOP, title="A"),
        PREFIX + "B": page("/dominiondeck/C", title="B"),
        PREFIX + "C": page(title="C"),
        PREFIX + "D": page(title="D"),
    }


class Env:
    def __init__(self, test: unittest.TestCase):
        self.clock = FakeClock()
        self.site, self.other = Site(self.clock), Site(self.clock)
        test.addCleanup(self.site.close)
        test.addCleanup(self.other.close)
        tmp = tempfile.TemporaryDirectory()
        test.addCleanup(tmp.cleanup)
        self.data = Path(tmp.name) / "data"
        self.locks = Path(tmp.name)
        self.base = self.site.base
        self.site.pages = default_pages(self.site, self.other)

    def hooks(self) -> crawl.Hooks:
        return crawl.Hooks(self.clock, lock_dir=self.locks)

    def run(self, cmd: str, *extra: str, data: Path | None = None) -> tuple[int, str, str]:
        argv = [cmd, "--base-url", self.base, "--data-dir", str(data or self.data), *extra]
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = crawl.main(argv, hooks=self.hooks())
        return code, out.getvalue(), err.getvalue()

    def fetch(self, *extra: str):
        return self.run("fetch", *(extra if "--window" in extra else ("--window", "any", *extra)))

    def stop_record(self):
        path = self.data / "stop.json"
        return json.loads(path.read_text()) if path.exists() else None

    def indexed(self) -> list[str]:
        path = self.data / "index.jsonl"
        return [json.loads(line)["url"] for line in path.read_text().splitlines()] if path.exists() else []

    def is_saved(self, path: str) -> bool:
        return (self.data / "pages" / (hashlib.sha1((self.base + path).encode()).hexdigest() + ".html.gz")).exists()

    def saved_text(self, path: str) -> str:
        name = hashlib.sha1((self.base + path).encode()).hexdigest()
        return gzip.decompress((self.data / "pages" / f"{name}.html.gz").read_bytes()).decode()


def git_config() -> tuple[dict[str, str], Path | None]:
    """The git config values and the common git directory, read from the files; no process is started."""
    root = next((p for p in (HERE, *HERE.parents) if (p / ".git").exists()), None)
    if root is None:
        return {}, None
    dot = root / ".git"
    gitdir = Path(dot.read_text().split(":", 1)[1].strip()) if dot.is_file() else dot
    common = (gitdir / (gitdir / "commondir").read_text().strip()).resolve() if (gitdir / "commondir").exists() else gitdir
    values, section = {}, ""
    for path in (Path.home() / ".gitconfig", Path.home() / ".config/git/config", common / "config", gitdir / "config.worktree"):
        for line in path.read_text(errors="replace").splitlines() if path.is_file() else []:
            if m := re.match(r'\s*\[\s*([\w.-]+)(?:\s+"([^"]*)")?\s*\]', line):
                section = ".".join(filter(None, (m[1].lower(), m[2])))
            elif m := re.match(r"\s*([\w-]+)\s*=\s*(.*?)\s*$", line):
                values[f"{section}.{m[1].lower()}"] = m[2].strip('"')
    return values, common


def names_of_this_checkout() -> set[str]:
    """The words that must not appear in a tracked file, read from the checkout at run time."""
    values, common = git_config()
    remote = re.search(r"[:/]([^/:]+/[^/]+?)(?:\.git)?$", values.get("remote.origin.url", ""))  # owner/repository
    people = [values.get("user.name", ""), values.get("user.email", "").split("@")[0], remote[1] if remote else ""]
    whole = [HERE.parents[1].name, common.parent.name if common else ""]
    words = [w for text in people for w in re.split(r"[^a-z0-9_]+", text.lower())]
    return {w for w in [*(n.lower() for n in whole), *words] if len(w) >= 5 and not w.isdigit()}


def gaps(site: Site) -> list[float]:
    """The time between requests, on the monotonic clock."""
    return [b.m - a.m for a, b in zip(site.requests, site.requests[1:])]


class Base(unittest.TestCase):
    """A fake wiki for each test. The real sleep, connections off the loopback and name lookups are
    refused for the whole module, at import."""

    def setUp(self):
        self.env = Env(self)
        self.site = self.env.site

    def crawler(self, *extra: str) -> crawl.Crawler:
        hooks = self.env.hooks()
        args = crawl.build_parser().parse_args(
            ["fetch", "--base-url", self.env.base, "--data-dir", str(self.env.data), "--window", "any", *extra])
        cfg = crawl.make_config(args, hooks)
        return crawl.Crawler(cfg, crawl.Store(cfg.data_dir, self.env.clock), hooks)


class Rule01Robots(Base):
    def test_r01_robots_first_and_its_rules_hold(self):
        code, _, _ = self.env.fetch()
        self.assertEqual(code, 0)
        paths = self.site.paths()
        self.assertEqual(paths[0], "/robots.txt")
        self.assertFalse([p for p in paths if "?" in p or "::" in p])
        self.assertNotIn(PREFIX + "SecretFromComment", paths)

    def test_r01_probe_also_starts_with_robots(self):
        self.env.run("probe")
        self.assertEqual(self.site.paths()[0], "/robots.txt")

    def test_r01_a_page_the_site_disallows_is_never_requested(self):
        self.site.pages["/robots.txt"].body += "Disallow: /dominiondeck/B\n"
        self.env.fetch()
        self.assertNotIn(PREFIX + "B", self.site.paths())
        self.assertIn(PREFIX + "A", self.site.paths())

    def test_r01_matcher(self):
        robots = crawl.parse_robots(ROBOTS.format(base="x"))
        self.assertTrue(robots.allows("/dominiondeck/A"))
        self.assertFalse(robots.allows("/dominiondeck/A?x=1"))
        self.assertFalse(robots.allows("/dominiondeck/::cmd/x"))
        self.assertTrue(robots.allows("/dominiondeck/:Config"))
        self.assertTrue(robots.allows("/common/a?x=1"), "the longer Allow beats the shorter Disallow")
        ends = crawl.parse_robots("User-agent: *\nDisallow: /*.json$\n")
        self.assertFalse(ends.allows("/a.json"))
        self.assertTrue(ends.allows("/a.json5"))
        tie = crawl.parse_robots("User-agent: *\nDisallow: /ab\nAllow: /ab\n")
        self.assertTrue(tie.allows("/abc"))
        ours = crawl.parse_robots("User-agent: polite-research-crawler\nDisallow: /x\n\nUser-agent: *\nDisallow: /\n")
        self.assertTrue(ours.allows("/y"))
        self.assertFalse(ours.allows("/x1"))

    def test_r01_the_group_is_chosen_by_product_token_not_by_substring(self):
        other = "User-agent: *\nDisallow: /\n"
        for agent in ("a", "polite", "crawler", "research-crawler", "polite-research-crawler-x", "polite-research-crawler2"):
            self.assertFalse(crawl.parse_robots(f"User-agent: {agent}\nAllow: /\n\n{other}").allows("/x"), agent)
        for agent in ("polite-research-crawler", "Polite-Research-Crawler", "polite-research-crawler/0.1"):
            self.assertTrue(crawl.parse_robots(f"User-agent: {agent}\nAllow: /\n\n{other}").allows("/x"), agent)

    def test_r01_the_rules_are_applied_to_the_decoded_path_too(self):
        self.env.fetch()
        asked = [p for p in self.site.paths() if "%3" in p.upper() or "%2E" in p.upper()]
        self.assertEqual(asked, [], "A%3Fcmd=edit and Foo/%3A%3Aattach are what the Disallow lines forbid once decoded")
        robots = crawl.parse_robots(ROBOTS.format(base="x"))
        crawler = self.crawler()
        crawler.robots = robots
        self.assertFalse(crawler.eligible(self.env.base + PREFIX + "A%3Fcmd=edit"))
        self.assertFalse(crawler.eligible(self.env.base + PREFIX + "Foo/%3A%3Aattach"))
        self.assertTrue(crawler.eligible(self.env.base + PREFIX + "A"))

    def test_r01_unusable_robots_stops_after_one_request(self):
        faults = {"404": Page("no", 404, "text/plain"), "500": Page("no", 500, "text/plain"),
                  "html": Page("<html><body>hi</body></html>", 200, "text/html"),
                  "html-as-text": Page("<!DOCTYPE html><html>", 200, "text/plain")}
        for name, fault in faults.items():
            with self.subTest(name):
                env = Env(self)
                env.site.pages["/robots.txt"] = fault
                code, _, _ = env.fetch()
                self.assertEqual(code, 1)
                self.assertEqual(env.site.paths(), ["/robots.txt"])
                self.assertIsNotNone(env.stop_record())

    def test_r01_a_longer_crawl_delay_replaces_the_interval(self):
        self.site.pages["/robots.txt"].body += "Crawl-delay: 90\n"
        self.env.fetch()
        self.assertGreater(len(self.site.requests), 3)
        self.assertTrue(all(g >= 90 for g in gaps(self.site)), gaps(self.site))


    def test_r01_a_line_that_is_not_name_colon_value_stops_wherever_it_stands(self):
        # Plant: parse_robots skips a line without a colon once a group has started.
        for text in ("User-agent: *\nDisallow /dominiondeck/Secret\n", "Disallow /x\nUser-agent: *\n", "User-agent: *\nDisallow\n",
                     "User-agent: *\n: value\n", "User-agent: *\nDisallow /x: y\n", "User-agent: *\nDisallow: /a\nplain words\n"):
            with self.subTest(text), self.assertRaises(ValueError):
                crawl.parse_robots(text)
        site = Env(self)
        site.site.pages["/robots.txt"] = Page("User-agent: *\nDisallow /dominiondeck/Secret\n", ctype="text/plain")
        code, _, err = site.fetch()
        self.assertEqual((code, site.site.paths()), (1, ["/robots.txt"]))
        self.assertIn("robots.txt is not usable", err)

    def test_r01_unknown_fields_that_are_well_formed_do_not_stop_the_run(self):
        text = ("User-agent: *\nAllow: /dominiondeck/A\nHost: example.invalid\nClean-param: a /x\nRequest-rate: 1/5\n"
                "X-Anything: whatever\nDisallow: /dominiondeck/Secret\nNoindex:\n")
        robots = crawl.parse_robots(text)
        self.assertEqual((robots.allows("/dominiondeck/Secret"), robots.allows("/dominiondeck/A")), (False, True))

    def test_r01_a_file_with_bare_carriage_returns_is_read_line_by_line(self):
        # Plant: parse_robots splits on "\n" only (the whole file is then one line and the Disallow is lost).
        self.site.pages["/robots.txt"] = Page(raw=b"User-agent: *\rDisallow: /dominiondeck/Secret\r", ctype="text/plain")
        self.site.pages[TOP] = page("/dominiondeck/Secret", "/dominiondeck/A")
        self.site.pages[PREFIX + "Secret"] = page(title="secret")
        self.assertEqual(self.env.fetch()[0], 0)
        self.assertNotIn(PREFIX + "Secret", self.site.paths())
        self.assertIn(PREFIX + "A", self.site.paths())

    def test_r01_a_crawl_delay_holds_across_runs(self):
        self.site.pages["/robots.txt"].body += "Crawl-delay: 90\n"
        self.env.fetch("--max-pages", "1")
        self.env.fetch("--max-pages", "1")
        self.assertEqual(len(self.site.requests), 4)
        self.assertTrue(all(g >= 90 for g in gaps(self.site)), gaps(self.site))
        self.assertIn("crawl-delay\t90", (self.env.data / "events.log").read_text())

    def test_r01_a_crawl_delay_over_what_the_tool_waits_stops_and_is_not_shortened(self):
        self.site.pages["/robots.txt"].body += "Crawl-delay: 700\n"
        code, _, err = self.env.fetch()
        self.assertEqual((code, self.site.paths(), self.env.clock.sleeps), (1, ["/robots.txt"], [61]))
        self.assertIn("does not shorten", err)


    BOM_ROBOTS = "\ufeffUser-agent: *\nDisallow: /dominiondeck/Secret\nDisallow: /*/::*\n"

    def bom_site(self):
        self.site.pages["/robots.txt"] = Page(self.BOM_ROBOTS, ctype="text/plain")
        self.site.pages[TOP] = page("/dominiondeck/Secret", "/dominiondeck/Foo/::attach", "/dominiondeck/A")
        self.site.pages[PREFIX + "Secret"] = page(title="secret")

    def test_r01_a_byte_order_mark_does_not_hide_the_first_line(self):
        # Plant: decode with "utf-8" in decode_robots (the first line then reads as an unknown line and the run stops;
        # with the old parser it was skipped and the Disallow lines after it dropped).
        self.bom_site()
        code, _, _ = self.env.fetch()
        self.assertEqual(code, 0)
        self.assertEqual(self.site.paths(), ["/robots.txt", TOP, PREFIX + "A", PREFIX + "C"])
        self.assertIn("frontier: 0\n", self.env.run("status")[1])

    def test_r01_status_reads_the_saved_robots_without_the_mark_too(self):
        # Plant: Store.saved_robots decodes with "utf-8".
        self.bom_site()
        self.env.fetch()
        self.assertTrue((self.env.data / "robots.txt").read_bytes().startswith(b"\xef\xbb\xbf"))
        robots = crawl.Store(self.env.data, self.env.clock).saved_robots()
        self.assertEqual((robots.allows("/dominiondeck/Secret"), robots.allows("/dominiondeck/A")), (False, True))

    def test_r01_a_robots_file_that_does_not_decode_or_has_a_stray_line_first_stops_the_run(self):
        # Plant: parse_robots skips a line before the first User-agent that it does not read.
        bad = {
            "not utf-8": b"\xff\xfeUser-agent: *\nDisallow: /\n",
            "a rule before any group": b"Disallow: /dominiondeck/Secret\nUser-agent: *\nAllow: /\n",
            "an unknown key first": b"Host: example.invalid\nUser-agent: *\nAllow: /\n",
            "a line with no colon first": b"garbage\nUser-agent: *\nAllow: /\n",
            "a mark in the middle of the first word": "User\ufeff-agent: *\nAllow: /\n".encode(),
        }
        for name, body in bad.items():
            with self.subTest(name):
                env = Env(self)
                env.site.pages["/robots.txt"] = Page(raw=body, ctype="text/plain")
                code, _, err = env.fetch()
                self.assertEqual((code, env.site.paths()), (1, ["/robots.txt"]))
                self.assertIn("robots.txt is not usable", err)
                self.assertIsNotNone(env.stop_record())
        fine = "# a comment\n\nSitemap: https://x.invalid/s.xml\nCrawl-delay: 5\nUser-agent: *\nDisallow: /*?\n"
        self.assertEqual(crawl.parse_robots(fine).crawl_delay, 5)

    def test_r01_the_largest_crawl_delay_anywhere_in_the_file_counts(self):
        # Plant: parse_robots keeps only the Crawl-delay of the chosen group, or none before the first group.
        text = "Crawl-delay: 30\n" + ROBOTS.format(base="x") + "User-agent: someone-else\nCrawl-delay: 45\n"
        self.assertEqual(crawl.parse_robots(text).crawl_delay, 45)
        self.site.pages["/robots.txt"].body = text
        self.env.fetch("--max-pages", "2")
        self.assertGreater(len(self.site.requests), 2)
        self.assertTrue(all(g >= 45 for g in gaps(self.site)), gaps(self.site))

class Rule02OneHost(Base):
    def test_r02_a_redirect_to_a_page_already_saved_is_not_fetched_again(self):
        self.site.pages[TOP] = page("/dominiondeck/D", "/dominiondeck/A")
        self.site.pages[PREFIX + "A"] = Page("", 301, headers={"Location": PREFIX + "D"})
        self.assertEqual(self.env.fetch()[0], 0)
        self.assertEqual(self.site.paths().count(PREFIX + "D"), 1)
        self.assertIn(PREFIX + "A", self.site.paths())
        rows = {r["url"]: r for r in map(json.loads, (self.env.data / "index.jsonl").read_text().splitlines())}
        self.assertEqual((rows[self.env.base + PREFIX + "A"]["status"], rows[self.env.base + PREFIX + "A"]["file"]), (301, None))

    def test_r02_get_only_and_no_cookies(self):
        self.env.fetch()
        self.assertEqual({r.method for r in self.site.requests}, {"GET"})
        self.assertFalse([r for r in self.site.requests if "Cookie" in r.headers])

    def test_r02_redirect_off_the_host_stops_the_run(self):
        targets = {"other host": lambda env: env.other.base + PREFIX + "Z",
                   "same host, disallowed path": lambda env: env.base + PREFIX + "Foo/::x",
                   "same host, query": lambda env: env.base + PREFIX + "A?x=1"}
        for name, target in targets.items():
            with self.subTest(name):
                env = Env(self)
                env.site.pages[PREFIX + "A"] = Page("", 302, headers={"Location": target(env)})
                code, _, _ = env.fetch()
                self.assertEqual(code, 1)
                self.assertEqual(env.other.requests, [])
                self.assertEqual(env.site.paths()[-1], PREFIX + "A")
                self.assertIn("redirect", env.stop_record()["reason"])

    def test_r02_a_redirect_inside_the_wiki_is_followed_once(self):
        # Plant: remove any one code from REDIRECTS.
        for code in (301, 302, 303, 307, 308):
            with self.subTest(code):
                env = Env(self)
                env.site.pages[PREFIX + "A"] = Page("", code, headers={"Location": PREFIX + "D"})
                self.assertEqual(env.fetch()[0], 0)
                self.assertEqual(env.site.paths().count(PREFIX + "D"), 1)
        env = Env(self)
        env.site.pages[PREFIX + "A"] = Page("", 301, headers={"Location": PREFIX + "D"})
        env.site.pages[PREFIX + "D"] = Page("", 301, headers={"Location": PREFIX + "C"})
        self.assertEqual(env.fetch()[0], 1)
        self.assertIn("second redirect", env.stop_record()["reason"])
        self.assertNotIn(PREFIX + "C", env.site.paths()[: env.site.paths().index(PREFIX + "D")])


class Rule03Pace(Base):
    def test_r03_gap_is_interval_plus_jitter(self):
        self.env.fetch()
        self.assertGreater(len(self.site.requests), 4)
        self.assertTrue(all(g >= 61 for g in gaps(self.site)), gaps(self.site))

    def test_r03_robots_is_paced_too(self):
        self.env.fetch("--interval", "30")
        self.assertGreaterEqual(self.site.requests[1].t - self.site.requests[0].t, 31)

    def test_r03_an_interval_below_the_floor_is_refused(self):
        for bad in ("4", "10", "29", "29.99", "0", "-10", "nan", "inf", "-inf", "601", "1e400"):
            with self.subTest(bad):
                for cmd in ("fetch", "probe"):
                    code, _, err = self.env.run(cmd, "--interval=" + bad)
                    self.assertEqual((code, self.site.requests), (2, []))
                    self.assertIn("at least 30", err)

    def test_r03_the_limits_of_the_other_numbers_are_refused_before_a_request(self):
        for option, bad in (("--max-pages", "0"), ("--max-pages", "-1"), ("--max-pages", "3401"),
                            ("--window", "25:00-26:00"), ("--window", "02:60-03:00"), ("--window", "02:00-02:00"),
                            ("--window", "２:００-３:００"), ("--window", "2:00-3:00")):
            with self.subTest(option + " " + bad):
                self.assertEqual(self.env.run("fetch", f"{option}={bad}")[0], 2)
                self.assertEqual(self.site.requests, [])
        self.assertEqual(self.env.run("status", "--sample=-1")[0], 2)
        self.assertEqual(self.env.run("fetch", "--window", "any", "--interval", "600", "--max-pages", "1")[0], 0, "the limits themselves are allowed")

    def test_r03_max_pages_goes_up_to_3400_and_is_1000_unless_told(self):
        # Plants: MAX_PAGES is 1000 or 3401; DEFAULT_MAX_PAGES is 3400 or the parser's default is a number of its own.
        parse = crawl.build_parser().parse_args
        data = str(crawl.SOURCES / "x")
        self.assertEqual((crawl.MAX_PAGES, crawl.DEFAULT_MAX_PAGES), (3400, 1000))
        self.assertEqual(crawl.make_config(parse(["fetch", "--data-dir", data]), self.env.hooks()).max_pages, 1000)
        for pages, accepted in ((1, True), (1000, True), (1001, True), (3400, True), (3401, False), (0, False)):
            with self.subTest(pages):
                args = parse(["fetch", "--base-url", self.env.base, "--data-dir", data, "--max-pages", str(pages)])
                if accepted:
                    self.assertEqual(crawl.make_config(args, self.env.hooks()).max_pages, pages)
                else:
                    with self.assertRaises(crawl.ConfigError):
                        crawl.make_config(args, self.env.hooks())
        self.assertEqual(self.env.run("fetch", "--window", "any", "--max-pages", "3400")[0], 0, "the whole command line takes 3400")

    def test_r03_a_crawl_delay_that_is_not_a_number_or_is_too_long_stops_after_robots(self):
        for bad in ("nan", "inf", "-5", "abc", "", "601", "1e9"):
            with self.subTest(repr(bad)):
                env = Env(self)
                env.site.pages["/robots.txt"].body += f"Crawl-delay: {bad}\n"
                code, _, err = env.fetch()
                self.assertEqual((code, env.site.paths()), (1, ["/robots.txt"]))
                self.assertIn("Crawl-delay", env.stop_record()["reason"])
        for good in ("0", "5", "600"):
            robots = crawl.parse_robots(f"User-agent: *\nCrawl-delay: {good}\n")
            self.assertEqual(robots.crawl_delay, float(good))

    def test_rA_a_step_of_the_wall_clock_never_shortens_a_wait(self):
        # Plant: Clock.monotonic in FakeClock returns the wall clock (the pace on time.time).
        original = crawl.Store.records

        def stepping(step):
            def records(store):
                self.env.clock.step(step)  # while the files are read at the start
                return original(store)
            return records

        for step in (3600, -3600):
            with self.subTest(step):
                env = self.env = Env(self)
                env.site.pages[TOP].step = step  # while a page is processed
                env.site.pages[PREFIX + "B"].step = -step
                env.clock.on_sleep = lambda: env.clock.step(step if env.clock.sleeps[-1] > 5 else 0)  # during a wait
                start = env.clock.monotonic()
                with mock.patch.object(crawl.Store, "records", stepping(step)):
                    self.assertEqual(env.fetch()[0], 0)
                self.assertGreaterEqual(env.site.requests[0].m - start, 11, "robots.txt waits in full")
                self.assertGreater(len(env.site.requests), 4)
                self.assertTrue(all(g >= 11 for g in gaps(env.site)), gaps(env.site))

    def test_rA_every_run_waits_the_full_interval_before_its_first_request(self):
        # Plant: next_at = 0.0 in Crawler.__init__.
        start = self.env.clock.monotonic()
        self.assertEqual(self.env.fetch("--max-pages", "1")[0], 0)
        self.assertGreaterEqual(self.site.requests[0].m - start, 61, "the first run waits too")
        ended = self.env.clock.monotonic()
        with open(self.env.data / "requests.log", "a") as log:  # the previous run's times are not read
            log.write(f"{datetime.fromtimestamp(START).astimezone().isoformat()}\tGET\tx\t200\t-100000000\t0\n")
        self.assertEqual(self.env.fetch("--max-pages", "1")[0], 0)
        self.assertGreaterEqual(self.site.requests[2].m - ended, 61)

    def test_rA_a_carried_crawl_delay_below_the_interval_does_not_shorten_the_first_wait(self):
        # Plant: self.delay = store.carried_delay() or cfg.interval in Crawler.__init__.
        self.env.data.mkdir(parents=True)
        (self.env.data / "events.log").write_text(f"{datetime.fromtimestamp(START).astimezone().isoformat()}\tcrawl-delay\t3.0\n")
        start = self.env.clock.monotonic()
        self.assertEqual(self.env.fetch()[0], 0)
        self.assertGreaterEqual(self.site.requests[0].m - start, 61)
        self.assertTrue(all(g >= 61 for g in gaps(self.site)), gaps(self.site))

    def test_rA_a_carried_crawl_delay_that_is_not_in_range_stops_the_run(self):
        # Plant: drop the range check in crawl.seconds; nan then gives max(interval, nan) = interval.
        for bad in ("nan", "inf", "-1", "601", "abc", ""):
            with self.subTest(repr(bad)):
                env = Env(self)
                env.data.mkdir(parents=True)
                (env.data / "events.log").write_text(f"{datetime.fromtimestamp(START).astimezone().isoformat()}\tcrawl-delay\t{bad}\n")
                code, _, err = env.fetch()
                self.assertEqual((code, env.site.requests), (1, []))
                self.assertIn("events.log carries Crawl-delay", env.stop_record()["reason"])

    def test_r03_a_slow_response_adds_a_minute_and_two_in_a_row_stop(self):
        self.site.pages[TOP].delay = 4
        self.env.fetch()
        top, nxt = self.site.requests[1], self.site.requests[2]
        self.assertGreaterEqual(nxt.t - top.t, 60)
        self.assertGreater(len(self.site.requests), 3, "one slow response does not stop the run")
        env = Env(self)
        env.site.pages[TOP].delay = 4
        env.site.pages[PREFIX + "A"].delay = 4
        code, _, _ = env.fetch()
        self.assertEqual((code, env.site.paths()), (1, ["/robots.txt", TOP, PREFIX + "A"]))
        self.assertIn("slow", env.stop_record()["reason"])


    def test_rA_a_slow_last_response_is_carried_into_the_next_run(self):
        # Plant: Crawler.__init__ ignores carried.slow_wait; or get() never writes the slow-wait event.
        self.site.pages[PREFIX + "A"].delay = 4
        self.env.fetch("--max-pages", "2", "--interval", "30")
        self.assertEqual(self.site.paths(), ["/robots.txt", TOP, PREFIX + "A"])
        self.assertIn("slow-wait\t60.0", (self.env.data / "events.log").read_text())
        first = len(self.env.clock.sleeps)
        self.env.fetch("--max-pages", "1", "--interval", "30")
        self.assertEqual(self.env.clock.sleeps[first], 60)
        second = len(self.env.clock.sleeps)
        self.env.fetch("--max-pages", "1", "--interval", "30")
        self.assertEqual(self.env.clock.sleeps[second], 31, "a response that was not slow lets go of the carried wait")
        self.assertIn("slow-wait\t0.0", (self.env.data / "events.log").read_text())

    def test_rA_a_carried_slow_wait_that_is_not_in_range_stops_the_run(self):
        # Plant: Store.carried does not check the number of a slow-wait line.
        for bad in ("nan", "-1", "601", "abc"):
            with self.subTest(repr(bad)):
                env = Env(self)
                env.data.mkdir(parents=True)
                (env.data / "events.log").write_text(f"{datetime.fromtimestamp(START).astimezone().isoformat()}\tslow-wait\t{bad}\n")
                code, _, _ = env.fetch()
                self.assertEqual((code, env.site.requests), (1, []))
                self.assertIn("events.log carries slow-wait", env.stop_record()["reason"])

class Rule04Stop(Base):
    FAULTS = {
        "403": Page("no", 403), "429": Page("no", 429), "500": Page("no", 500), "503": Page("no", 503),
        "not html": Page("png", 200, "image/png"),
        "cf-mitigated header": Page("<html></html>", 200, headers={"cf-mitigated": "challenge"}),
        "challenge screen": Page("<html><title>Just a moment...</title></html>"),
        "maintenance screen": Page("<html><body>ただいまメンテナンス中です</body></html>"),
        "challenge title on a large page": Page(f"<html><head><title>Just a moment...</title></head><body>{'x' * 25_000}</body></html>"),
        "challenge heading on a large page": Page(f"<html><body><h1><span>Attention</span> Required</h1>{'x' * 25_000}</body></html>"),
        "maintenance title on a large page": Page(f"<html><head><TITLE>メンテナンス中</TITLE></head><body>{'x' * 25_000}</body></html>"),
    }

    def test_r04_each_fault_ends_the_run_and_keeps_it_ended(self):
        for name, fault in self.FAULTS.items():
            with self.subTest(name):
                env = Env(self)
                env.site.pages[PREFIX + "A"] = fault
                code, _, err = env.fetch()
                self.assertEqual(code, 1)
                self.assertEqual(env.site.paths()[-1], PREFIX + "A", "nothing is requested after the fault")
                self.assertEqual(env.site.paths().count(PREFIX + "A"), 1, "no retry")
                self.assertTrue(env.stop_record()["reason"])
                self.assertNotIn(env.base + PREFIX + "A", env.indexed())
                self.assertFalse(env.is_saved(PREFIX + "A"), "a page that stops the run is not saved")
                before = len(env.site.requests)
                for cmd in ("fetch", "probe"):
                    self.assertEqual(env.run(cmd)[0], 3)
                self.assertEqual(len(env.site.requests), before, "a stop record blocks every request")

    def test_r04_every_challenge_word_is_a_challenge(self):
        # Plant: remove any one word from TITLE_MARKERS or BODY_MARKERS.
        crawler = self.crawler()
        for word in ("just a moment", "attention required", "checking your browser", "under maintenance", "メンテナンス中"):
            big = f"<html><head><title>{word.title()}</title></head><body>{'x' * 25_000}</body></html>"
            self.assertTrue(crawler.is_challenge(crawl.Reply(200, {}, big.encode())), word)
        for word in ("cf-browser-verification", "challenges.cloudflare.com", "cf-challenge"):
            self.assertTrue(crawler.is_challenge(crawl.Reply(200, {}, f"<html><body>{word}</body></html>".encode())), word)

    def test_r04_a_large_page_that_only_mentions_the_words_is_an_ordinary_page(self):
        self.site.pages[PREFIX + "A"] = Page(f"<html><head><title>A</title></head><body><h1>A</h1><p>メンテナンス中 just a moment</p>{'x' * 25_000}</body></html>")
        self.assertEqual(self.env.fetch()[0], 0)
        self.assertTrue(self.env.is_saved(PREFIX + "A"))

    def test_r04_a_body_over_the_limit_stops_the_run_and_is_not_saved(self):
        self.site.pages[PREFIX + "A"] = Page(f"<html><body>{'x' * 8000}</body></html>")
        with mock.patch.object(crawl, "MAX_BODY", 4000):
            code, _, err = self.env.fetch()
        self.assertEqual(code, 1)
        self.assertIn("body over 4000", self.env.stop_record()["reason"])
        self.assertFalse(self.env.is_saved(PREFIX + "A"))
        self.assertEqual(self.site.paths()[-1], PREFIX + "A")

    def test_r04_only_clear_stop_with_a_reason_lifts_it(self):
        self.site.pages[PREFIX + "A"] = Page("no", 403)
        self.env.fetch()
        with contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
            self.env.run("clear-stop")
        self.assertIsNotNone(self.env.stop_record())
        self.assertEqual(self.env.run("clear-stop", "--reason", "I read the notice and it is fine")[0], 0)
        self.assertIn("I read the notice and it is fine", (self.env.data / "events.log").read_text())
        self.site.pages[PREFIX + "A"] = page(title="A")
        self.assertEqual(self.env.fetch()[0], 0)
        self.assertIn(PREFIX + "A", self.site.paths())

    def test_r04_a_missing_page_is_recorded_and_three_in_a_row_stop(self):
        self.site.pages[TOP] = page("/dominiondeck/N1", "/dominiondeck/N2", "/dominiondeck/A")
        self.assertEqual(self.env.fetch()[0], 0)
        self.assertEqual([r["status"] for r in map(json.loads, (self.env.data / "index.jsonl").read_text().splitlines())][1:3], [404, 404])
        env = Env(self)
        env.site.pages[TOP] = page(*(f"/dominiondeck/N{i}" for i in range(1, 6)))
        self.assertEqual(env.fetch()[0], 1)
        self.assertEqual(env.site.paths()[-1], PREFIX + "N3")
        self.assertIn("404", env.stop_record()["reason"])


    def test_r04_the_challenge_check_scans_a_bounded_prefix_and_finishes_fast(self):
        # Plant: search the whole page with the lazy patterns <h1[^>]*>(.*?)</h1> and <title[^>]*>(.*?)</title>
        # (250 KB of <h1> with no end took 38 s, of <title> 22 s; this test then fails after about a minute).
        crawler = self.crawler()
        for tag in ("h1", "title"):
            body = f"<{tag}>".encode() * (250_000 // (len(tag) + 2))
            started = time.perf_counter()
            self.assertFalse(crawler.is_challenge(crawl.Reply(200, {}, body)), tag)
            self.assertLess(time.perf_counter() - started, 1.0, tag)
        early = f"<html><head><title>Just a moment...</title></head><body>{'x' * 50_000}</body></html>"
        late = f"<html><head>{' ' * crawl.CHALLENGE_SCAN}<title>Just a moment...</title></head><body></body></html>"
        self.assertTrue(crawler.is_challenge(crawl.Reply(200, {}, early.encode())))
        self.assertFalse(crawler.is_challenge(crawl.Reply(200, {}, late.encode())), "words past the prefix are not read")

class Rule05Budget(Base):
    def test_r05_max_pages(self):
        self.assertEqual(self.env.fetch("--max-pages", "2")[0], 0)
        self.assertEqual(len([p for p in self.site.paths() if p != "/robots.txt"]), 2)

    def test_r05_a_run_of_3400_pages_stops_at_exactly_3400_page_requests(self):
        # Plants: the stop compares with > instead of >=; MAX_PAGES caps the run itself at 1000.
        self.site.pages[TOP] = page(*(f"/dominiondeck/P{i}" for i in range(3500)))
        for i in range(3500):
            self.site.pages[f"{PREFIX}P{i}"] = Page("<html><body><p>a</p></body></html>")
        code, out, _ = self.env.fetch("--max-pages", "3400")
        self.assertEqual(code, 0)
        self.assertEqual(len([p for p in self.site.paths() if p != "/robots.txt"]), 3400)
        self.assertEqual(len(self.env.indexed()), 3400)
        self.assertIn("--max-pages 3400 reached", out)

    def test_r05_a_window_that_crosses_midnight_is_open_on_both_sides_of_it(self):
        # Plants: in_window uses `and` for a window whose start is after its end; seconds_until_open does not add a day.
        window = crawl.parse_window("20:30-07:30")
        self.assertEqual(window, (20 * 60 + 30, 7 * 60 + 30))
        at = lambda day, hour, minute: datetime(2026, 12, day, hour, minute).timestamp()
        for moment, open_ in ((at(18, 20, 29), False), (at(18, 20, 30), True), (at(18, 23, 59), True), (at(19, 0, 0), True),
                              (at(19, 7, 29), True), (at(19, 7, 30), False), (at(19, 12, 0), False)):
            with self.subTest(datetime.fromtimestamp(moment).isoformat()):
                self.assertEqual(crawl.in_window(window, moment), open_)
        self.assertEqual(crawl.seconds_until_open(window, at(19, 12, 0)), 8.5 * 3600, "to 20:30 the same day")
        self.assertEqual(crawl.seconds_until_open(window, at(19, 7, 30)), 13 * 3600, "from the closing minute to 20:30")
        self.assertEqual(crawl.seconds_until_open(window, at(19, 21, 0)), 23.5 * 3600, "past today's opening, the next one is tomorrow's")

    def test_r05_a_run_waits_for_a_window_that_crosses_midnight_and_stops_at_its_end(self):
        # Plant: the wait or the stop treats the window as ending before it starts.
        self.env.clock.t = datetime(2026, 12, 19, 12, 0, 0).timestamp()
        self.site.pages[TOP] = page(*(f"/dominiondeck/P{i}" for i in range(3500)))
        for i in range(3500):
            self.site.pages[f"{PREFIX}P{i}"] = Page("<html><body><p>a</p></body></html>")
        code, out, _ = self.env.run("fetch", "--window", "20:30-07:30", "--wait-for-window", "--interval", "30", "--max-pages", "3400")
        self.assertEqual(code, 0)
        self.assertIn("the time window closed", out)
        first, last = (datetime.fromtimestamp(self.site.requests[i].t) for i in (0, -1))
        self.assertEqual((first.day, first.hour), (19, 20), "waited from noon to the evening")
        self.assertEqual((last.day, last.hour, last.minute < 30), (20, 7, True), "and stopped before 07:30 the next morning")
        saved = len(self.env.indexed())
        self.assertTrue(1200 < saved < 1350, f"11 hours at 31 s a page, not the 3400 asked for: {saved}")

    def test_r05_outside_the_window_nothing_is_requested(self):
        code, out, _ = self.env.run("fetch", "--window", "08:00-09:00")
        self.assertEqual((code, self.site.requests), (0, []))
        self.assertIn("no request made", out)

    def test_r05_wait_for_window_sleeps_until_it_opens(self):
        self.assertEqual(self.env.run("fetch", "--window", "03:00-04:00", "--wait-for-window")[0], 0)
        self.assertGreaterEqual(self.site.requests[0].t - START, 3600)
        self.assertGreaterEqual(datetime.fromtimestamp(self.site.requests[0].t).hour, 3)

    def test_r05_it_stops_when_the_window_closes(self):
        code, out, _ = self.env.run("fetch", "--window", "02:00-02:01", "--interval", "30")
        self.assertEqual(code, 0)
        self.assertIn("window closed", out)
        self.assertNotIn(PREFIX + "B", self.site.paths())
        self.assertIsNone(self.env.stop_record())


class Rule06NeverTwice(Base):
    def test_r06_a_saved_page_is_not_requested_again(self):
        self.env.fetch()
        first = len(self.site.requests)
        self.assertEqual(self.env.fetch()[0], 0)
        self.assertEqual(self.site.paths()[first:], ["/robots.txt"])
        self.assertEqual(len({p for p in self.site.paths()[1:first]}), first - 1)
        self.assertTrue(all(g >= 11 for g in gaps(self.site)), "the pace holds across runs")

    def test_r06_the_index_is_append_only_json_lines(self):
        self.env.fetch()
        rows = [json.loads(l) for l in (self.env.data / "index.jsonl").read_text().splitlines()]
        self.assertEqual({"url", "status", "time", "bytes", "sha256", "file", "removed", "to_end", "cut", "names_removed", "names_unsure"}, set(rows[0]))
        self.assertEqual([r["url"] for r in rows][:2], [self.env.base + TOP, self.env.base + PREFIX + "A"])

    def test_r06_one_run_at_a_time(self):
        self.env.data.mkdir(parents=True)
        with open(self.env.data / "run.lock", "a") as held:
            fcntl.flock(held, fcntl.LOCK_EX | fcntl.LOCK_NB)
            code, _, err = self.env.fetch()
        self.assertEqual((code, self.site.requests), (4, []))
        self.assertIn("lock", err)


    SPELLINGS = ("https://example.invalid", "https://example.invalid:443", "https://EXAMPLE.invalid", "https://example.invalid.",
                 "https://example.invalid.:443", "https://Example.Invalid:0443")

    def test_one_run_per_host_whatever_its_spelling_and_the_temporary_directory(self):
        # Plants: key the lock by the origin as written; put it under tempfile.gettempdir().
        hooks = self.env.hooks()
        self.assertEqual(len({crawl.host_lock_path(o, hooks) for o in self.SPELLINGS}), 1)
        self.assertEqual(crawl.host_lock_path("https://b\u00fccher.invalid", hooks), crawl.host_lock_path("https://xn--bcher-kva.invalid", hooks))
        port = self.env.base.rsplit(":", 1)[1]
        self.assertEqual(crawl.host_lock_path(self.env.base, hooks), crawl.host_lock_path(f"http://127.0.0.1:0{port}", hooks))
        other = {crawl.host_lock_path(o, hooks) for o in ("http://example.invalid", "https://example.invalid:8443", "https://example.invalid:444")}
        self.assertEqual(len(other | {crawl.host_lock_path(self.SPELLINGS[0], hooks)}), 4)
        home = self.env.locks / "home"
        paths = set()
        with mock.patch.object(Path, "home", return_value=home):
            for tmpdir in ("/var/folders/one", "/tmp", "/somewhere/else"):
                with mock.patch.dict(os.environ, {"TMPDIR": tmpdir}):
                    paths.add(crawl.host_lock_path(self.SPELLINGS[0], None))
        self.assertEqual({p.parent for p in paths}, {home / crawl.HOST_LOCK_DIR})
        self.assertEqual(len(paths), 1)
        self.assertFalse(home.exists(), "choosing the lock's place creates nothing")

    def test_a_base_url_not_in_its_one_form_is_refused_before_anything_else(self):
        # Plant: make_config accepts the base url as written.
        port = self.env.base.rsplit(":", 1)[1]
        for bad in (f"http://127.0.0.1:0{port}", f"{self.env.base}/", f"{self.env.base}{PREFIX}", f"HTTP://127.0.0.1:{port}",
                    f"http://127.0.0.1.:{port}", f"http://user@127.0.0.1:{port}", "https://example.invalid:443", "https://Example.invalid",
                    "https://example.invalid.", "https://b\u00fccher.invalid", "http://127.0.0.1:x"):
            with self.subTest(bad), contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()) as err:
                code = crawl.main(["probe", "--base-url", bad, "--data-dir", str(self.env.data)], hooks=self.env.hooks())
                self.assertEqual((code, self.site.requests), (2, []))
                self.assertIn("--base-url must be", err.getvalue())
        self.assertFalse(self.env.data.exists())
        held = open(crawl.host_lock_path(self.env.base, self.env.hooks()), "a")
        self.addCleanup(held.close)
        fcntl.flock(held, fcntl.LOCK_EX | fcntl.LOCK_NB)
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            code = crawl.main(["fetch", "--base-url", f"http://127.0.0.1:0{port}", "--data-dir", str(self.env.locks / "other")],
                              hooks=self.env.hooks())
        self.assertEqual((code, self.site.requests), (2, []), "the spelling that used to slip past the lock is refused")

    OTHER_SPELLINGS_OF_THE_LOOPBACK = ("127.1", "2130706433", "0x7f.0.0.1", "0177.0.0.1", "127.0.1", "[::1]", "[0:0:0:0:0:0:0:1]",
                                       "[::ffff:127.0.0.1]", "127.0.0.1.", "user@127.0.0.1", "localhost", "LOCALHOST")

    def refused(self, url: str, hooks) -> str:
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = crawl.main(["probe", "--base-url", url, "--data-dir", str(self.env.data)], hooks=hooks)
        self.assertEqual((code, self.site.requests), (2, []), url)
        self.assertIn("--base-url must be exactly", err.getvalue(), url)
        return err.getvalue()

    def test_the_tool_serves_one_host_so_every_other_spelling_of_an_address_is_refused(self):
        # Plant: make_config does not call base_url_allowed (or it accepts any canonical origin).
        port = self.env.base.rsplit(":", 1)[1]
        for host in self.OTHER_SPELLINGS_OF_THE_LOOPBACK:
            with self.subTest(host):
                self.refused(f"http://{host}:{port}", self.env.hooks())
        for url in ("https://wikiwiki.jp.", "https://WIKIWIKI.jp", "https://wikiwiki.jp:443", "http://wikiwiki.jp", "https://wikiwiki.jp/",
                    "https://www.wikiwiki.jp", f"https://127.0.0.1:{port}", "http://127.0.0.1:0", "http://127.0.0.1:65536",
                    "http://127.0.0.1:99999", f"http://127.0.0.1:+{port}", f"http://127.0.0.1:{port}\n", "http://127.0.0.1"):
            with self.subTest(url):
                self.refused(url, self.env.hooks())
        self.assertFalse(self.env.data.exists())
        self.assertEqual(list(self.env.locks.glob("*.lock")), [], "no lock was taken for a refused address")

    def test_only_the_built_in_origin_is_accepted_and_the_fake_server_only_in_a_test(self):
        # Plant: base_url_allowed accepts the loopback without the test hooks.
        parse = crawl.build_parser().parse_args
        port = self.env.base.rsplit(":", 1)[1]
        for hooks in (None, self.env.hooks()):
            cfg = crawl.make_config(parse(["probe", "--data-dir", str(crawl.SOURCES / "x")]), hooks)
            self.assertEqual(cfg.origin, "https://wikiwiki.jp", "the README's default, with no --base-url")
        cfg = crawl.make_config(parse(["probe", "--base-url", self.env.base, "--data-dir", str(self.env.data)]), self.env.hooks())
        self.assertEqual(cfg.origin, self.env.base)
        with self.assertRaises(crawl.ConfigError) as refused:  # the data directory is inside sources/, so only the address can refuse
            crawl.make_config(parse(["probe", "--base-url", f"http://127.0.0.1:{port}", "--data-dir", str(crawl.SOURCES / "x")]), None)
        self.assertIn("--base-url", str(refused.exception))
        keys = {crawl.host_key(o) for o in (crawl.DEFAULT_BASE, self.env.base)}
        self.assertEqual(keys, {"wikiwiki.jp:443", f"127.0.0.1:{port}"}, "the lock key has these two shapes only")


class LockDirectory(Base):
    def run_with_lock_dir(self, folder: Path):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = crawl.main(["probe", "--base-url", self.env.base, "--data-dir", str(self.env.data)],
                              hooks=crawl.Hooks(self.env.clock, lock_dir=folder))
        return code, err.getvalue()

    def test_a_lock_directory_that_is_a_file_or_cannot_be_made_is_a_clean_exit_2(self):
        # Plant: take_lock does not catch the OSError of mkdir (a traceback, not a message).
        occupied = self.env.locks / "occupied"
        occupied.write_text("not a directory")
        dangling = self.env.locks / "dangling"
        dangling.symlink_to(self.env.locks / "nowhere")
        for name, folder in {"a file": occupied, "below a file": occupied / "sub", "a dangling link": dangling}.items():
            with self.subTest(name):
                code, err = self.run_with_lock_dir(folder)
                self.assertEqual((code, self.site.requests), (2, []))
                self.assertIn("error:", err)
                self.assertIn("lock", err)
                self.assertNotIn("Traceback", err)
        self.assertIsNone(self.env.stop_record(), "a run that did not start writes no stop record")


class StopRecordAfterTheLock(Base):
    def write_record(self):
        self.env.data.mkdir(parents=True, exist_ok=True)
        (self.env.data / "stop.json").write_text(json.dumps({"time": "t", "reason": "written by another run"}))

    def test_the_stop_record_is_read_after_the_lock_is_taken(self):
        original = crawl.take_lock

        def lock_after_a_record(path):
            self.write_record()  # the other run writes its record and lets go, just before this run locks
            return original(path)

        with mock.patch.object(crawl, "take_lock", lock_after_a_record):
            for cmd in ("fetch", "probe"):
                self.assertEqual(self.env.run(cmd)[0], 3, cmd)
        self.assertEqual(self.site.requests, [])

    def test_a_record_written_while_the_run_waits_for_the_pace_is_honoured(self):
        self.env.clock.on_sleep = self.write_record
        code, _, err = self.env.fetch()
        self.assertEqual((code, self.site.paths()), (3, []))
        self.assertIn("another run", err)
        self.assertEqual(self.env.stop_record()["reason"], "written by another run", "the record is left as it was")

    def test_a_record_written_while_the_run_waits_for_the_window_is_honoured(self):
        self.env.clock.on_sleep = self.write_record
        code, _, _ = self.env.run("fetch", "--window", "03:00-04:00", "--wait-for-window")
        self.assertEqual((code, self.site.requests), (3, []))

    def test_rA_a_stop_record_blocks_whatever_it_contains(self):
        # Plant: Store.stop_reason returns None when the parsed content is falsy.
        for content in ("", "null", "{}", "[]", "0", '""', "{not json", "\xff"):
            with self.subTest(repr(content)):
                env = Env(self)
                env.data.mkdir(parents=True)
                (env.data / "stop.json").write_text(content, encoding="latin-1")
                for cmd in ("fetch", "probe"):
                    self.assertEqual(env.run(cmd)[0], 3, cmd)
                self.assertIn("stop record: its content cannot be read", env.run("status")[1])
                self.assertEqual(env.site.requests, [])
                self.assertEqual((env.data / "stop.json").read_text(encoding="latin-1"), content, "only clear-stop removes it")
                self.assertEqual(env.run("clear-stop", "--reason", "read it")[0], 0)
                self.assertFalse((env.data / "stop.json").exists())
        env = Env(self)
        env.data.mkdir(parents=True)
        (env.data / "stop.json").symlink_to(env.data / "nowhere")
        self.assertEqual((env.run("fetch")[0], env.site.requests), (2, []), "a link is refused before it is read")


class RuleAFilesReadBack(Base):
    """Every file of the tool's own that is read back must parse as the tool wrote it, or nothing is requested."""

    def stamp(self):
        return datetime.fromtimestamp(START).astimezone().isoformat()

    def assert_refused(self, env, name, cmd="fetch", code=1):
        out = env.run(cmd)
        self.assertEqual((out[0], env.site.requests), (code, []), out[2])
        self.assertIn(name, out[2])
        if code == 1:
            self.assertIn(name, env.stop_record()["reason"])

    def saved_env(self):
        env = Env(self)
        self.assertEqual(env.fetch("--max-pages", "1")[0], 0)
        env.site.requests.clear()
        return env

    def test_rA_a_broken_index_line_stops_the_run(self):
        # Plant: is_record returns True.
        good = lambda env: json.loads((env.data / "index.jsonl").read_text().splitlines()[0])
        breaks = {
            "not json": lambda r: "{not json",
            "a key missing": lambda r: json.dumps({k: v for k, v in r.items() if k != "removed"}),
            "a file outside pages": lambda r: json.dumps(r | {"file": "../../x.html.gz"}),
            "a url not in the one form": lambda r: json.dumps(r | {"url": r["url"].replace("dominiondeck", "%64ominiondeck")}),
            "a bool for a count": lambda r: json.dumps(r | {"removed": True}),
            "a line cut short": lambda r: json.dumps(r)[:-3],
        }
        for name, make in breaks.items():
            with self.subTest(name):
                env = self.saved_env()
                line = make(good(env))
                (env.data / "index.jsonl").write_text(line + ("" if name == "a line cut short" else "\n"))
                self.assert_refused(env, "index.jsonl")
                self.assertEqual(env.run("status")[0], 2)

    def test_rA_a_saved_page_that_is_not_what_was_saved_stops_the_run(self):
        # Plant: Store.read_page skips the sha256 comparison.
        for name, content in (("not gzip", b"plain"), ("another page", gzip.compress(b"<a href='/dominiondeck/X'>x</a>"))):
            with self.subTest(name):
                env = self.saved_env()
                (env.data / crawl.page_file(env.base + TOP)).write_bytes(content)
                self.assert_refused(env, "pages/")

    def test_rA_a_broken_events_line_stops_the_run(self):
        # Plant: Store.carried_delay skips the check of each line.
        for line in ("abc", f"{self.stamp()}\tsomething\tx", f"{self.stamp()}\tcrawl-delay", "yesterday\tcrawl-delay\t5"):
            with self.subTest(line):
                env = Env(self)
                env.data.mkdir(parents=True)
                (env.data / "events.log").write_text(line + "\n")
                self.assert_refused(env, "events.log")

    def test_rA_a_broken_strip_json_stops_the_run(self):
        # Plant: load_strip accepts a string for selectors.
        for content in ("{not json", '["div"]', '{"selectors": "div"}', '{"selectors": [""]}', '{"selectors": [1]}', '{"selectors": ["a b"]}'):
            with self.subTest(content):
                env = Env(self)
                env.data.mkdir(parents=True)
                (env.data / "strip.json").write_text(content)
                self.assert_refused(env, "strip.json")

    def test_rA_a_lock_that_is_not_the_empty_file_the_tool_makes_refuses_the_run(self):
        # Plant: Store.lock skips the fstat check.
        for name in ("written in", "a directory", "a link"):
            with self.subTest(name):
                env = Env(self)
                env.data.mkdir(parents=True)
                lock = env.data / "run.lock"
                if name == "written in":
                    lock.write_text("x")
                elif name == "a directory":
                    lock.mkdir()
                else:
                    lock.symlink_to(env.data / "elsewhere")
                self.assert_refused(env, "run.lock", code=2)
                self.assertIsNone(env.stop_record(), "a run without the lock writes no record")


class Rule07WhatIsFetched(Base):
    def test_rC_one_url_per_page_judged_in_the_form_it_is_sent(self):
        # Plants: drop remove_dot_segments; keep %41 encoded in _form; skip the decoded-form refusal in canonical.
        crawler = self.crawler()
        crawler.robots_read = True
        host = urlsplit(self.env.base).netloc
        page_url, want = self.env.base + PREFIX + "A", self.env.base + PREFIX
        card = "%E3%82%AB%E3%83%BC%E3%83%89"
        table = {  # href: the URL that is judged, sent and logged, or None when refused
            "./B": want + "B", "B": want + "B", "../dominiondeck/B": want + "B", "../other/B": None,
            PREFIX + "./B": want + "B", PREFIX + "%2e%2e/x": None, "//other.host" + PREFIX + "B": None,
            f"https://{host}.evil.example{PREFIX}B": None, "C\nD": want + "CD", "C\tD": want + "CD",
            "C D": want + "C%20D", "カード": want + card, card.lower(): want + card, "%41": want + "A", "A": want + "A",
            f"{self.env.base}{PREFIX}x/./B": want + "x/B", PREFIX + "%252e%252E/x": None, PREFIX + "a/%2E./x": None,
            PREFIX + "a%5Cb": None, PREFIX + "a\\b": None, PREFIX + "a%00b": None, "http:///dominiondeck/B": None,
            self.env.base.upper() + PREFIX + "B": want + "B", PREFIX + "a%2fb": want + "a%2Fb", "B?x=1": None,
            "B#frag": want + "B", "mailto:someone@example.com": None,
        }
        for href, expected in table.items():
            with self.subTest(href):
                self.assertEqual(crawler.link(href, page_url), expected)
                if expected:
                    self.assertEqual(crawl.canonical(expected, expected), expected, "the form is stable")

    def test_rC_the_form_keeps_reserved_characters_and_decodes_unreserved_ones(self):
        # Plant: remove any one character from UNRESERVED or PATH_SAFE.
        unreserved = "-._~" + "azAZ09"
        self.assertEqual(crawl.canonical(PREFIX + "".join(f"%{ord(c):02X}" for c in unreserved), "http://h/"), "http://h" + PREFIX + unreserved)
        self.assertEqual(crawl.canonical(PREFIX + "a:@!$&'()*+,;=b", "http://h/"), "http://h" + PREFIX + "a:@!$&'()*+,;=b")

    def test_rC_robots_and_the_exclusions_are_judged_on_every_decoding(self):
        # Plants: decode once in Robots.allows; decode once in excluded.
        twice = [PREFIX + "%253A%253Acmd/list", PREFIX + "A%253Fcmd=edit", PREFIX + "%2553ecret",
                 PREFIX + "%E3%82%B3%E3%83%A1%E3%83%B3%E3%83%88%252FBob"]
        self.site.pages["/robots.txt"].body += f"Disallow: {PREFIX}Secret\n"
        self.site.pages[TOP] = page(*twice, "/dominiondeck/A")
        self.assertEqual(self.env.fetch()[0], 0)
        self.assertEqual([p for p in self.site.paths() if p in twice], [])
        self.assertIn(PREFIX + "A", self.site.paths())
        crawler = self.crawler()
        crawler.robots = crawl.parse_robots(self.site.pages["/robots.txt"].body)
        for path in twice:
            self.assertFalse(crawler.eligible(self.env.base + path), path)

    def test_rC_robots_judges_the_form_sent_and_its_decoded_path(self):
        robots = crawl.parse_robots("User-agent: *\nDisallow: /dominiondeck/%e3%82%ab\nDisallow: /dominiondeck/Z\n")
        for path in ("/dominiondeck/%E3%82%AB", "/dominiondeck/%5A"):
            self.assertFalse(robots.allows(crawl.canonical(path, "http://h/").removeprefix("http://h")), path)

    def test_r07_the_gate_requests_only_what_robots_judged_in_the_form_it_sends(self):
        crawler = self.crawler()
        with self.assertRaises(crawl.Stop):
            crawler.get(self.env.base + PREFIX + "A", "page")  # robots.txt has not been read
        crawler.load_robots()
        for url, kind in ((PREFIX + "a%2fb", "page"), (PREFIX + "A?x=1", "page"), (PREFIX + "Foo/::x", "page"),
                          (PREFIX + ":Config", "page"), ("/sitemap-index.xml?x=1", "sitemap"), ("/dominiondeck/../x", "page")):
            with self.subTest(url), self.assertRaises(crawl.Stop):
                crawler.get(self.env.base + url, kind)
        with self.assertRaises(crawl.Stop):
            crawler.get(self.env.other.base + PREFIX + "Z", "page")
        self.assertEqual((self.site.paths(), self.env.other.requests), (["/robots.txt"], []))
        crawler.get(self.env.base + PREFIX + "A", "page")
        self.assertEqual(self.site.paths()[-1], PREFIX + "A")

    def test_r07_a_sitemap_address_with_a_query_is_not_requested_and_the_probe_says_so(self):
        self.site.pages["/robots.txt"].body = ROBOTS.format(base=self.site.base).replace("index.xml", "index.xml?x=1")
        code, out, _ = self.env.run("probe")
        self.assertEqual((code, self.site.paths()), (0, ["/robots.txt", TOP]))
        self.assertIn("sitemap: not requested (the listed address has a query or a dot segment", out)

    def test_r07_only_ordinary_wiki_pages_are_requested(self):
        self.env.fetch()
        self.assertEqual(sorted(self.site.paths()), sorted(["/robots.txt", TOP, PREFIX + "A", PREFIX + "B", PREFIX + "C", PREFIX + "D", PREFIX + "E"]),
                         "a/../D and ./E resolve to D and E")
        self.assertEqual(self.env.other.requests, [])

    def test_r07_seeds_extend_the_frontier_under_the_same_filters(self):
        self.env.data.mkdir(parents=True)
        (self.env.data / "seeds.txt").write_text("# seeds\n/dominiondeck/D\n/dominiondeck/:Config\n/other/P\n\n")
        self.env.fetch()
        self.assertIn(PREFIX + "D", self.site.paths())
        self.assertNotIn(PREFIX + ":Config", self.site.paths())
        self.assertNotIn("/other/P", self.site.paths())

    def test_r07_the_exclusion_table_covers_other_users_and_system_pages(self):
        origin = "http://h"
        extensions = ".png .jpg .jpeg .gif .webp .svg .ico .css .js .pdf .zip .gz .mp3 .mp4 .woff .woff2".split()
        for name in ("コメント/Bob", "Comments/Bob", ":Config", "pic.PNG", *(f"a{e}" for e in extensions)):
            self.assertTrue(crawl.excluded(crawl.canonical(PREFIX + name, origin + TOP)), name)
        self.assertFalse(crawl.excluded(crawl.canonical(PREFIX + "Smithy", origin + TOP)))


class Rule08WhatIsSaved(Base):
    def test_r08_forms_and_comment_elements_are_removed_before_saving(self):
        self.env.fetch()
        text = self.env.saved_text(TOP)
        self.assertIn("keep this text", text)
        for gone in ("<form", "Comment-box", "user-comment", "SecretFromComment", "msg"):
            self.assertNotIn(gone, text)
        self.assertNotIn("pcmt_area", text, "the wiki engine's own comment plugin class is removed by default")
        self.assertIn("sidebar", text, "only forms, comment elements and the strip.json selectors are removed")

    def test_rB_the_index_and_status_count_what_the_stripper_removed_and_cut(self):
        # Plant: Crawler.record writes removed 0, to_end False and cut None.
        self.site.pages[PREFIX + "A"] = page(extra='<div class="comment">never closed')
        self.env.fetch()
        rows = {r["url"]: r for r in map(json.loads, (self.env.data / "index.jsonl").read_text().splitlines())}
        top, a = rows[self.env.base + TOP], rows[self.env.base + PREFIX + "A"]
        self.assertEqual((top["removed"], top["to_end"], top["cut"]), (5, False, None))
        body = self.site.pages[PREFIX + "A"].body
        self.assertEqual((a["removed"], a["to_end"], a["cut"]), (1, True, [body.index("</body>"), "</body> while <div> is open"]))
        self.assertEqual(self.env.saved_text(PREFIX + "A"), body[:body.index('<div class="comment">')])
        out = self.env.run("status")[1]
        self.assertIn("stripper: 6 elements removed; 1 of 5 pages cut at an irregularity (to_end)\n  1 x </body> while <div> is open\n", out)

    def test_r08_strip_json_adds_selectors(self):
        self.env.data.mkdir(parents=True)
        (self.env.data / "strip.json").write_text(json.dumps({"selectors": ["div.sidebar", "#pcmt_area"]}))
        self.env.fetch()
        text = self.env.saved_text(TOP)
        self.assertNotIn("side", text.replace("sidebar", ""))
        self.assertNotIn("pcmt_area", text)
        self.assertIn("keep this text", text)
        self.assertEqual(sorted(p.name for p in (self.env.data / "pages").iterdir()), sorted(
            hashlib.sha1((self.env.base + p).encode()).hexdigest() + ".html.gz" for p in (TOP, PREFIX + "A", PREFIX + "B", PREFIX + "C", PREFIX + "D")))

    def test_r08_the_data_directory_must_be_inside_sources(self):
        def config(path):
            args = crawl.build_parser().parse_args(["status", "--base-url", crawl.DEFAULT_BASE, "--data-dir", str(path)])
            return crawl.make_config(args, None)

        self.assertEqual(config(crawl.SOURCES / "wiki-jp-crawl").data_dir, (crawl.SOURCES.resolve() / "wiki-jp-crawl"))
        for outside in (crawl.SOURCES, crawl.SOURCES / ".." / "x", self.env.data, Path("/tmp/x")):
            with self.assertRaises(crawl.ConfigError, msg=str(outside)):
                config(outside)
        err = io.StringIO()
        with contextlib.redirect_stderr(err):
            code = crawl.main(["fetch", "--base-url", crawl.DEFAULT_BASE, "--data-dir", str(self.env.data)])
        self.assertEqual((code, self.site.requests), (2, []))
        self.assertIn("must be inside", err.getvalue())


class Rule09Identity(Base):
    def test_r09_user_agent_names_the_interval_and_no_browser(self):
        self.env.fetch()
        agents = {r.headers["User-Agent"] for r in self.site.requests}
        self.assertEqual(agents, {"polite-research-crawler/0.1 (personal non-commercial research; one request per 60 s; obeys robots.txt)"})
        env = Env(self)
        env.fetch("--interval", "45", "--contact", "a note from the human")
        (agent,) = {r.headers["User-Agent"] for r in env.site.requests}
        self.assertIn("one request per 45 s", agent)
        self.assertTrue(agent.endswith("; a note from the human)"))
        for word in ("Mozilla", "Chrome", "Safari"):
            self.assertNotIn(word, agent)

    def test_r09_no_file_of_the_tool_names_the_project_a_person_or_an_address(self):
        words = names_of_this_checkout()
        self.assertTrue(words or git_config()[1] is None, "this is a git checkout, so its names must have been found")
        for path in [*HERE.glob("*.py"), HERE / "README.md"]:
            text = path.read_text().lower()
            for word in words:
                self.assertNotIn(word, text, f"{path.name} holds a name taken from this checkout")
        self.assertIsNone(re.search(r"[\w.]+@[\w-]+\.[\w.]+", (HERE / "crawl.py").read_text()))


class Rule10Audit(Base):
    def test_r10_every_request_is_one_log_line(self):
        self.site.pages[PREFIX + "B"] = Page("gone", 404)
        self.env.fetch()
        lines = [l.split("\t") for l in (self.env.data / "requests.log").read_text().splitlines()]
        self.assertEqual(len(lines), len(self.site.requests))
        for fields, seen in zip(lines, self.site.requests):
            stamp, method, url, status, ms, size = fields
            datetime.fromisoformat(stamp)
            self.assertEqual((method, url), ("GET", self.env.base + seen.path))
            self.assertTrue(status.isdigit() and ms.isdigit())
            self.assertEqual(int(size), self.site.served[seen.path])
        self.assertIn("404", [l[3] for l in lines])


class NightGuards(Base):
    """What protects the human from a night spent on pages cut near their start."""

    def wide_site(self, count: int, cut_page):
        """The top page links to P0 to P{count-1}; cut_page(i) says whether Pi is cut at an irregularity."""
        self.site.pages[TOP] = page(*(f"/dominiondeck/P{i}" for i in range(count)))
        for i in range(count):
            self.site.pages[f"{PREFIX}P{i}"] = Page(
                "<html><body><p>a<div>b</div></p></body></html>" if cut_page(i) else "<html><body><p>a</p></body></html>")

    def test_a_run_stops_after_twenty_pages_when_most_of_them_were_cut(self):
        # Plant: stop_if_most_pages_are_cut never raises, or compares with >= instead of >.
        self.wide_site(30, lambda i: True)
        code, _, err = self.env.fetch()
        self.assertEqual((code, len(self.env.indexed()), len(self.site.requests)), (1, 20, 21))
        reason = self.env.stop_record()["reason"]
        self.assertIn("19 of the 20 pages saved in this run were cut", reason)
        self.assertIn("19 pages: <div> while <p> is open", reason)
        self.assertIn("STOPPED", err)
        self.assertEqual(self.env.fetch()[0], 3)

    def test_exactly_half_cut_does_not_stop_and_the_check_comes_again_at_a_hundred(self):
        # Plants: stop at half; check only once.
        self.wide_site(120, lambda i: i < 19 and i % 2 == 0 or i >= 19)
        code, _, _ = self.env.fetch()
        saved = len(self.env.indexed())
        self.assertEqual((code, saved), (1, 100), "page 20 had 10 of 20 cut and went on; page 100 had 90 of 100")
        self.assertIn("90 of the 100 pages", self.env.stop_record()["reason"])

    def test_the_check_comes_again_at_every_hundred_in_a_run_of_3400_pages(self):
        # Plant: the check stops at 1000 saved pages (a cap of its own), or runs only for the first 1000.
        # The top page and 519 pages are whole: at 1000 saved pages 480 are cut (not more than half), at 1100 it is 580.
        self.wide_site(3500, lambda i: i >= 519)
        code, _, _ = self.env.fetch("--max-pages", "3400")
        self.assertEqual((code, len(self.env.indexed())), (1, 1100))
        self.assertIn("580 of the 1100 pages", self.env.stop_record()["reason"])

    def test_a_short_run_is_checked_once_at_its_end_with_a_warning_only(self):
        # Plant: Done is not followed by warn_if_most_pages_are_cut; or the warning writes a stop record.
        self.wide_site(6, lambda i: True)
        code, out, err = self.env.fetch()
        self.assertEqual((code, len(self.env.indexed())), (0, 7))
        self.assertIn("done:", out)
        self.assertIn("WARNING: 6 of the 7 pages saved in this run were cut", err)
        self.assertIsNone(self.env.stop_record(), "a warning writes no stop record")
        self.assertEqual(self.env.fetch()[0], 0, "and the next run is not blocked")

    def test_the_end_of_run_warning_needs_five_pages_saved_and_more_than_half_cut(self):
        for count, cut_page in ((3, lambda i: True), (5, lambda i: i < 3), (6, lambda i: False)):
            with self.subTest(count):
                env = Env(self)
                env.site.pages[TOP] = page(*(f"/dominiondeck/P{i}" for i in range(count)))
                for i in range(count):
                    env.site.pages[f"{PREFIX}P{i}"] = Page("<html><body><p>a<div>b</div></p></body></html>" if cut_page(i)
                                                          else "<html><body><p>a</p></body></html>")
                code, _, err = env.fetch()
                self.assertEqual(code, 0)
                self.assertNotIn("WARNING", err)

    def test_a_run_with_few_cut_pages_goes_on(self):
        self.wide_site(30, lambda i: i % 5 == 0)
        self.assertEqual((self.env.fetch()[0], len(self.env.indexed())), (0, 31))

    def test_a_probe_that_finds_the_top_page_irregular_says_so_and_fetch_refuses_until_told(self):
        # Plant: fetch does not look at what the last probe found; or probe does not write it.
        self.site.pages[TOP] = Page('<html><body><p>a<div>x</div></p></body></html>')
        code, out, _ = self.env.run("probe")
        self.assertEqual(code, 0)
        self.assertIn("Do not start fetch: send this output to the developer", out)
        self.assertEqual(out.count("Do not start fetch"), 1)
        before = len(self.site.requests)
        code, _, err = self.env.fetch()
        self.assertEqual((code, len(self.site.requests), self.env.stop_record()), (2, before, None))
        self.assertIn("--accept-cut-pages", err)
        self.assertIn("do not start it", err)
        self.assertEqual(self.env.fetch("--accept-cut-pages")[0], 0, "the flag lets it start")
        self.assertGreater(len(self.site.requests), before)

    def test_a_later_probe_that_finds_the_top_page_regular_lets_fetch_start(self):
        self.site.pages[TOP] = Page('<html><body><p>a<div>x</div></p></body></html>')
        self.env.run("probe")
        self.site.pages[TOP] = Page("<html><body><p>a</p></body></html>")
        self.assertIn("markup: regular", self.env.run("probe")[1])
        self.assertEqual(self.env.fetch()[0], 0)

    def test_status_lists_the_cut_pages_and_a_sample_takes_them_first(self):
        # Plants: status writes no list; the sample is the first saved pages.
        self.site.pages[PREFIX + "B"] = page(extra='<div class="comment">never closed')
        self.env.fetch()
        code, out, _ = self.env.run("status", "--sample", "1")
        listing = self.env.data.resolve() / "cut-pages.tsv"
        body = self.site.pages[PREFIX + "B"].body
        self.assertEqual(listing.read_text(), f"{self.env.base}{PREFIX}B\t</body> while <div> is open\t{body.index('</body>')}\n")
        self.assertIn(f"cut pages: 1, listed with the reason and the byte offset in {listing}", out)
        name = hashlib.sha1((self.env.base + PREFIX + "B").encode()).hexdigest()
        self.assertIn(f"  {self.env.data.resolve() / 'pages' / (name + '.html.gz')}\n", out)
        self.assertEqual(out.count(".html.gz"), 1)

    def test_status_writes_no_list_when_no_page_was_cut(self):
        self.env.fetch()
        self.assertIn("cut pages: 0\n", self.env.run("status")[1])
        self.assertFalse((self.env.data / "cut-pages.tsv").exists())

class Commands(Base):
    def test_probe_makes_three_requests_saves_nothing_and_prints_names_only(self):
        code, out, _ = self.env.run("probe")
        self.assertEqual((code, self.site.paths()), (0, ["/robots.txt", "/sitemap-index.xml", TOP]))
        self.assertIn("3 entries, 2 mention dominiondeck", out)
        self.assertIn('class="Comment-box"', out)
        self.assertIn('id="pcmt_area"', out)
        self.assertIn("in-wiki links", out)
        self.assertIn("markup: regular\nremoved: 5 elements", out)
        self.assertNotIn("keep this text", out)
        self.assertEqual(sorted(p.name for p in self.env.data.iterdir()), ["events.log", "requests.log", "robots.txt", "run.lock"])

    def test_probe_says_where_the_top_page_is_irregular(self):
        # Plant: probe prints "markup: regular" whatever page.cut holds.
        self.site.pages[TOP] = Page('<html><body><p>a<div class="comment">x</div></p></body></html>')
        out = self.env.run("probe")[1]
        self.assertIn("markup: IRREGULAR at byte 16: <div> while <p> is open", out)
        self.assertIn("removed: 0 elements", out)

    def test_status_reads_only_local_files(self):
        self.env.fetch()
        before = len(self.site.requests)
        code, out, _ = self.env.run("status", "--sample", "2")
        self.assertEqual((code, len(self.site.requests)), (0, before))
        self.assertIn("saved 5", out)
        self.assertIn("frontier: 0\n", out)
        self.assertIn("stop record: none", out)
        self.assertIn("stripper: 5 elements removed; 0 of 5 pages cut", out)
        self.assertEqual(out.count("pages/"), 2)

    def test_the_test_guards_are_in_place(self):
        self.assertIs(time.sleep, no_real_sleep)
        self.assertIs(socket.create_connection, loopback_only)
        self.assertIs(socket.getaddrinfo, loopback_lookup_only)
        for name, original in ORIGINALS.items():
            self.assertIsNot(resolve(name), original, name)
        for lookup in (socket.gethostbyname, socket.gethostbyname_ex):
            with self.assertRaisesRegex(AssertionError, "a name lookup of localhost"):
                lookup("localhost")
        with self.assertRaises(AssertionError):
            crawl.Clock().sleep(1)
        here = ("0.0.0.0", self.site.server.server_address[1])  # not 127.0.0.1, yet it never leaves this machine
        with self.assertRaises(AssertionError):
            loopback_only(here)
        with self.assertRaises(AssertionError):
            socket.getaddrinfo(*here)
        with self.assertRaises(AssertionError):
            socket.getfqdn("127.0.0.1")

    def test_a_raw_socket_cannot_leave_the_loopback(self):
        # Plant: drop the socket.socket.connect and connect_ex line at the top of this file. The address is
        # one the guard refuses but that stays on this machine, so a missing guard is never a request elsewhere.
        here = ("0.0.0.0", self.site.server.server_address[1])
        for method in ("connect", "connect_ex"):
            with self.subTest(method), socket.socket() as raw, self.assertRaisesRegex(AssertionError, "0.0.0.0"):
                getattr(raw, method)(here)
        with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as raw:
            for args in ((b"x", here), (b"x", 0, here)):
                with self.assertRaisesRegex(AssertionError, "a sendto to 0.0.0.0"):
                    raw.sendto(*args)

    def test_the_readme_names_exactly_the_calls_the_tests_guard(self):
        # Plant: guard one more call in this file, or name one fewer in the README.
        readme = (HERE / "README.md").read_text()
        for name in GUARDED:
            self.assertIn(f"`{name}`", readme, name)
        named = set(re.findall(r"`((?:time|socket)\.[\w.]+)`", readme.split("守る決まり")[1].split("要求は、すべて")[0]))
        self.assertEqual(named - {"socket.socket.sendmsg"}, set(GUARDED), "sendmsg is named only as a call that is not guarded")

    def test_a_careless_test_class_still_cannot_sleep_for_real(self):
        # Plant: install the sleep guard in Base.setUp instead of at import.
        class Careless(Base):
            def setUp(self):
                pass

            def test_sleep(self):
                time.sleep(0.01)

        result = unittest.TestResult()
        Careless("test_sleep").run(result)
        self.assertEqual(len(result.failures), 1)
        self.assertIn("a real sleep", result.failures[0][1])

    def test_the_tests_start_no_process_and_every_test_class_is_guarded(self):
        # Plants: import subprocess here; define a class on unittest.TestCase.
        tree = ast.parse(Path(__file__).read_text())
        imported = {a.name.split(".")[0] for n in ast.walk(tree) if isinstance(n, ast.Import) for a in n.names}
        imported |= {n.module.split(".")[0] for n in ast.walk(tree) if isinstance(n, ast.ImportFrom) and n.module}
        self.assertLessEqual(imported, {"__future__", "ast", "contextlib", "crawl", "dataclasses", "datetime", "fcntl", "gzip",
                                        "hashlib", "http", "io", "json", "os", "pathlib", "random", "re", "socket", "socketserver", "sys", "tempfile",
                                        "threading", "time", "unittest", "urllib"})
        names = {n.id for n in ast.walk(tree) if isinstance(n, ast.Name)} | {n.attr for n in ast.walk(tree) if isinstance(n, ast.Attribute)}
        process = {"__import__", "import_module", "eval", "exec", "system", "popen", "fork", "forkpty", "subprocess", "asyncio"}
        self.assertFalse({n for n in names if n in process or n.startswith(("exec", "spawn", "posix_spawn"))})
        for value in list(globals().values()):
            if isinstance(value, type) and issubclass(value, unittest.TestCase):
                self.assertTrue(issubclass(value, Base), value.__name__)

    def test_status_runs_on_the_test_clock_and_makes_no_request(self):
        self.env.fetch("--max-pages", "1")
        before, slept = len(self.site.requests), list(self.env.clock.sleeps)
        self.assertEqual(self.env.run("status")[0], 0)
        self.assertEqual((len(self.site.requests), self.env.clock.sleeps), (before, slept))

    def test_the_real_host_is_refused_in_test_mode(self):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = crawl.main(["probe", "--base-url", "https://wikiwiki.jp", "--data-dir", str(self.env.data)],
                              hooks=self.env.hooks())
        self.assertEqual(code, 1)
        self.assertIn("test mode refuses", err.getvalue())
        self.assertEqual(self.env.clock.sleeps, [])

    def test_a_host_name_is_refused_even_when_it_points_at_this_machine(self):
        port = self.site.base.rsplit(":", 1)[1]
        argv = ["probe", "--base-url", f"http://localhost:{port}", "--data-dir", str(self.env.data)]
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            code = crawl.main(argv, hooks=self.env.hooks())
        self.assertEqual((code, self.site.requests), (2, []), "refused as a base url, before any request or lookup")

    def test_the_steps_of_the_readme_from_an_empty_directory(self):
        self.env.clock.t = datetime(2026, 12, 18, 23, 0, 0).timestamp()
        self.assertFalse(self.env.data.exists())
        self.assertEqual(self.env.run("probe")[0], 0)
        self.assertEqual(self.env.run("fetch", "--wait-for-window")[0], 0)
        self.assertGreaterEqual(datetime.fromtimestamp(self.site.requests[3].t).hour, 1)
        self.assertIn("saved 5", self.env.run("status", "--sample", "3")[1])
        self.env.site.pages[PREFIX + "F"] = Page("no", 403)
        (self.env.data / "seeds.txt").write_text("/dominiondeck/F\n")
        self.assertEqual(self.env.run("fetch", "--wait-for-window")[0], 1)
        self.assertIn("403", self.env.run("status")[1])
        self.assertEqual(self.env.run("fetch")[0], 3)



def strip(html: str, extra=()) -> crawl.Stripped:
    return crawl.strip_html(html, list(extra))


class RuleBRegularMarkup(Base):
    """The stripper reads markup it can read without doubt and cuts the page at the first irregularity."""

    def test_rB_the_reviews_leaking_inputs_are_cut_before_the_leak_or_removed(self):
        # Plants: count only the last class attribute; read <noscript> content as raw text; let </ div> close.
        cases = {  # html: the text kept
            '<div class="comment"><div>x</div>LEAK</div>k': "k",
            '<div class="comment"/>SECRET</div>k': "",
            "<form/>SECRET2": "",
            '<span><div class="comment">x</span>SECRET</div>kept': "<span>",
            '<b><div class="comment">x</b>SECRET</div>kept': "<b>",
            '<p><div class="comment">x</p>SECRET</div>': "<p>",
            '<div class="comment"><textarea></div>SECRET</textarea>s2</div>kept': "kept",
            '<div class="comment"><table><tr><td></div>SECRET</td></tr></table></div>k': "",
            '<div class="comment"><table></div>SECRET</table></div>k': "",
            '<div class="comment"><object></div>SECRET</object></div>k': "",
            '<div class="comment"><marquee></div>SECRET</marquee></div>k': "",
            '<span class="comment">x<div>y</span>SECRET</div></span>k': "",
            '<label class="comment">x<p>y</label>SECRET</p></label>k': "",
            '<li class="comment">x<ul></li>SECRET</ul></li>k': "",
            '<div class="comment"><select><option></div>SECRET</select></div>k': "",
            '<div class="comment" class="x">SECRET</div>k': "k",
            '<div id="comment" id="main">SECRET</div>k': "k",
            '<div class="x" class="comment">SECRET</div>k': "k",
            '<div class="comment"><noscript></div></noscript>SECRET</div>k': "",
            '<math><style><div class="comment">SECRET</div></style></math>k': "",
            '<div class="comment">x</ div>SECRET</div>k': "",
            '<div class="comment">x</div\0>SECRET</div>k': "",
            '<div\0 class="comment">SECRET</div\0>k': "",
            '<div class="comment" title="x>SECRET</div>k': "",
            '<p class="comment">x<div>keep</div>': "",
            '<svg><g class="comment"/></svg>keep': "keep",
            "<form><form>x</form>SECRET</form>": "",
            '<div class="comment"><!-- </div> -->LEAK</div>k': "k",
            '<p>a</p><div class="comment"><plaintext></div>SECRET</plaintext></div>k': "<p>a</p>",
            '<textarea>a</textarea x><div class="comment">SECRET</div>k</textarea>': "",
        }
        for html, kept in cases.items():
            with self.subTest(html):
                got = strip(html)
                self.assertNotIn("SECRET", got.text)
                self.assertNotIn("LEAK", got.text)
                self.assertEqual(got.text, kept)

    def test_rB_the_grammar_accepts_plain_markup(self):
        cases = {  # html: the text kept, when not the html itself
            '<!DOCTYPE html><html lang="ja"><head><meta charset="utf-8"><title>a</div></title></head><body><p>a</p></body></html>\n': None,
            "<div id=x class='y' data-a=\"1>2\" hidden>t</div>": None,
            '<br><br/><br /><img src="a.png" alt=""><a href="/x" title = "y">l</a>': None,
            "<p>a &amp; b &lt;c&gt; &</p>": None,
            "<!-- c </div> -->t<!---->": "t",
            "<ul><li>a</li></ul><ol><li>b</li></ol><menu><li>c</li></menu><dl><dt>a</dt><dd>b</dd></dl>": None,
            "<table> <caption>c</caption><colgroup><col></colgroup><thead><tr><th>h</th></tr></thead>"
            "<tbody><tr><td>d</td></tr></tbody><tfoot><tr><td>f</td></tr></tfoot></table>": None,
            "<table><col><tr><td><table><tr><td>x</td></tr></table></td></tr></table>": None,
            "<select><optgroup><option>a</option></optgroup><option>b</option></select><datalist><option>c</option></datalist>": None,
            "<ruby>a<rb>b</rb><rtc><rt>c</rt><rp>d</rp></rtc><rt>e</rt></ruby>": None,
            '<svg viewBox="0 0 1 1"><path d="M0"/><g><circle/></g><a></a></svg>t<math><mrow/></math>': "t",
            "<script>if (a < b && c) {}</script><style>p > a {}</style><textarea></div></textarea><script><!-- x --></script>": None,
            '<noscript><iframe src="x"></iframe></noscript><div class="a&amp;b">t</div>': None,
            "<p>a\r\nb\tc\x0c</p><custom-el>x</custom-el><b>bold <i>it</i></b>": None,
            '<p>x<a href="/A" class="comment-link">x</a>y</p>': "<p>xy</p>",
        }
        for html, kept in cases.items():
            with self.subTest(html):
                self.assertEqual((strip(html).text, strip(html).cut), (html if kept is None else kept, None))

    def test_rB_the_grammar_cuts_at_each_irregularity(self):
        # Each case: the html, the byte offset of the cut, a word of the reason.
        cases = [
            ("<div>\0</div>", 5, "control"), ("é<p>\x7f", 5, "control"),
            ("</ div>", 0, "not followed by a letter"), ("<div></div x>", 5, "end tag that is not well formed"),
            ('<a b="1"c="2">', 0, "start tag that is not well formed"), ("<a b/c>", 0, "start tag"), ("<a_b>", 0, "start tag"),
            ("<!-->", 0, "ends as it starts"), ("<!--->", 0, "ends as it starts"), ("<!-- a", 0, "without its end"),
            ("<!-- a --!> b -->", 0, "--!>"), ("<![CDATA[x]]>", 0, "<!"), ("<?xml ?>", 0, "processing instruction"),
            ("<!DOCTYPE>", 0, "<!"), ("a < b", 2, "starts no tag"), ("<div/>", 0, "<div/>"),
            ("<p>a<div>", 4, "<div> while <p> is open"), ("<div>a</span>", 6, "</span> while <div> is open"),
            ("</div>", 0, "nothing is open"), ("<div>", 5, "left open"), ("<li>x</li>", 0, "<li> inside <nothing>"),
            ("<table>x</table>", 7, "text directly inside <table>"), ("<table><div></div></table>", 7, "<div> directly inside <table>"),
            ("<html><head></head><div></div></html>", 19, "<div> directly inside <html>"),
            ("<html><body></body></html>x", 26, "text after"), ("<html><body></body><p>", 19, "<p> after"),
            ("<div></div><html>", 11, "<html> after the page has begun"), ("<html><head></head><head>", 19, "a second <head>"),
            ('<b class="comment">x<i>y</i></b>', 20, "only text"), ("<select><option>a<b>x</b></option></select>", 17, "only text"),
            ("<template>x</template>", 0, "<template>"), ("<noscript>x", 0, "<noscript> without"),
            ("<noscript><!-- </noscript> --></noscript>", 10, "</noscript> inside"),
            ("<script><!--<script></script>x</script>", 0, "<!-- and then <script"), ("<textarea>x", 0, "without its end tag"),
            ("<textarea>x</textarea/>", 11, "end tag of <textarea>"), ('<div class="&notcomment">x</div>', 0, "a & in a class"),
            ('<div id="a&b">x</div>', 0, "a & in a class"), ("<svg><div></div></svg>", 5, "inside svg"),
            ("<svg><foreignObject></foreignObject></svg>", 5, "inside svg"), ("<html><head><p></p></head></html>", 12, "directly inside <head>"),
        ]
        for html, offset, why in cases:
            with self.subTest(html):
                cut = strip(html).cut
                self.assertEqual(cut and cut[0], offset)
                self.assertIn(why, cut[1])

    def test_rB_a_class_or_id_is_compared_after_its_character_references(self):
        self.assertEqual((strip('<div class="&#99;omment">x</div>k').text, strip('<div id="C&#x4F;MMENT">x</div>k').text), ("k", "k"))
        self.assertEqual(strip('<div class="a&amp;comment">x</div>k').text, "k")

    def test_rB_every_entry_of_the_tables_is_needed(self):
        # Plant: remove any one name from any table of the stripper (VOID, RAW_TEXT, FORMATTING, ...).
        void = "area base br col embed hr img input link meta param source track wbr".split()
        for name in void:
            html = "<table><colgroup><col></colgroup></table>" if name == "col" else f"<div>a<{name}>b</div>"
            self.assertEqual(strip(html).cut, None, name)
        for name in "script style textarea title xmp iframe noembed noframes".split():
            got = strip(f'<div class="comment"><{name}></div>SECRET</{name}></div>k')
            self.assertEqual((got.text, got.removed, got.cut), ("k", 1, None), name)
        for name in "a b big code em font i nobr s small strike strong tt u".split():
            self.assertIn("only text", strip(f'<{name} class="comment">x<span>y</span></{name}>k').cut[1], name)
        for name in ("form", "svg", "math"):
            got = strip(f"<{name}>SECRET</{name}>k")
            self.assertEqual((got.text, got.removed, got.cut), ("k", 1, None), name)
        for name in ("plaintext", "template", "frameset"):
            self.assertEqual(strip(f"<{name}>x</{name}>").cut, (0, f"<{name}>"), name)
        headings = "h1 h2 h3 h4 h5 h6".split()
        closed_by = {
            "p": headings + "address article aside blockquote center details dialog dir div dl fieldset figcaption figure "
                            "footer form header hgroup hr listing main menu nav ol p pre search section summary table ul xmp".split(),
            **{h: headings for h in headings}, "a": ["a"], "button": ["button"], "form": ["form"], "nobr": ["nobr"], "noscript": ["noscript"],
        }
        for outer, closers in closed_by.items():
            for name in closers:
                html = f"<{outer}>x<{name}></{name}></{outer}>"
                self.assertEqual(strip(html).cut, (html.index(f"<{name}", 1), f"<{name}> while <{outer}> is open"))
        parents = {
            "head": ["html"], "body": ["html"], "li": ["ul", "ol", "menu"], "dd": ["dl"], "dt": ["dl"],
            "caption": ["table"], "colgroup": ["table"], "thead": ["table"], "tbody": ["table"], "tfoot": ["table"],
            "tr": ["table", "thead", "tbody", "tfoot"], "td": ["tr"], "th": ["tr"], "col": ["colgroup", "table"],
            "option": ["select", "optgroup", "datalist"], "optgroup": ["select"],
            "rb": ["ruby"], "rtc": ["ruby"], "rt": ["ruby", "rtc"], "rp": ["ruby", "rtc"],
        }
        around = {"tr": "table", "thead": "table", "tbody": "table", "tfoot": "table", "colgroup": "table", "rtc": "ruby", "optgroup": "select"}
        for name, allowed in parents.items():
            self.assertIn(f"<{name}> inside <div>", strip(f"<div><{name}>").cut[1])
            for parent in allowed:
                inner = f"<{parent}><{name}>" + ("" if name == "col" else f"</{name}>") + f"</{parent}>"
                html = f"<{around[parent]}>{inner}</{around[parent]}>" if parent in around else inner
                self.assertEqual(strip(html).cut, None, html)
        inside = {"html": "", "head": "<html>", "table": "", "thead": "<table>", "tbody": "<table>", "tfoot": "<table>",
                  "tr": "<table>", "colgroup": "<table>", "select": "", "optgroup": "<select>"}
        for parent, before in inside.items():
            html = f"{before}<{parent}><span>"
            self.assertEqual(strip(html).cut, (len(html) - 6, f"<span> directly inside <{parent}>"))
        for name in "base link meta title style script".split():
            html = f"<html><head><{name}>" + ("</%s>" % name if name in ("title", "style", "script") else "") + "</head></html>"
            self.assertEqual(strip(html).cut, None, name)
        for parent in "html head table thead tbody tfoot tr colgroup".split():
            html = f"{inside[parent]}<{parent}> x"
            self.assertEqual(strip(html).cut, (len(html) - 2, f"text directly inside <{parent}>"))
        self.assertIn("only text", strip("<select><option><b>").cut[1])
        foreign = ("b big blockquote body br center code dd div dl dt em embed font h1 h2 h3 h4 h5 h6 head hr i img li listing "
                   "menu meta nobr ol p pre ruby s small span strong strike sub sup table tt u ul var noscript plaintext "
                   "foreignObject desc annotation-xml mi mo mn ms mtext script style textarea title xmp iframe noembed noframes").split()
        for name in foreign:
            self.assertEqual(strip(f"<svg><{name}></{name}></svg>").cut[0], 5, name)
        for name in ("html", "head", "body", "tbody", "colgroup"):
            with self.assertRaises(ValueError, msg=name):
                crawl.parse_selector(name)
        self.assertEqual(crawl.parse_selector("tbody.x"), ("tbody", "", "x"))

    def test_rB_strip_json_only_removes_more(self):
        extra = [crawl.parse_selector(s) for s in ("div.side", "#ad", "span")]
        self.assertEqual(strip('<div class="side x">a</div><p id="ad">b</p><span>c</span><div>d</div>', extra).text, "<div>d</div>")

    def test_rB_the_tool_does_not_use_the_standard_html_parser(self):
        tree = ast.parse((HERE / "crawl.py").read_text())
        modules = {a.name for n in ast.walk(tree) if isinstance(n, ast.Import) for a in n.names}
        modules |= {n.module for n in ast.walk(tree) if isinstance(n, ast.ImportFrom)}
        self.assertNotIn("html.parser", modules)

    def test_rB_the_wiki_engines_comment_plugin_class_is_removed_by_default(self):
        # Plant: remove "pcmt" from REMOVED_WORDS.
        for html in ('<div class="pcmt">X</div>k', '<div id="PCMT_3">X</div>k', '<div class="a-pcmt-b">X</div>k'):
            got = strip(html)
            self.assertEqual((got.text, got.removed, got.cut), ("k", 1, None), html)
        readme = (HERE / "README.md").read_text()
        for word in crawl.REMOVED_WORDS:
            self.assertIn(f"`{word}`", readme, "the README lists the default removed words")

    def test_rB_a_start_tag_is_judged_against_every_open_element_not_the_innermost_one(self):
        # Plant: misplaced() judges CLOSED_BY on stack[-1] only.
        cases = {
            "<p><span><div>x</div></span></p>": (9, "<div> while <p> is open"),
            "<a><b><a>x</a></b></a>": (6, "<a> while <a> is open"),
            "<h1><span><h2>x</h2></span></h1>": (10, "<h2> while <h1> is open"),
            "<button><span><button>x</button></span></button>": (14, "<button> while <button> is open"),
        }
        for html, cut in cases.items():
            self.assertEqual(strip(html).cut, cut, html)

    def test_rB_nesting_beyond_the_limit_is_cut_there_and_costs_no_more_than_the_limit(self):
        # Plant: drop the MAX_DEPTH check; 40,000 nested elements then take about 14 s.
        limit = crawl.MAX_DEPTH
        self.assertEqual(strip("<div>" * limit + "</div>" * limit).cut, None)
        for html in ("<div>" * 40_000, "<div><b>" * 20_000):
            started = time.perf_counter()
            got = strip(html)
            self.assertLess(time.perf_counter() - started, 1.0)
            self.assertEqual(got.cut[1], f"more than {limit} elements open at once", html[:11])
        self.assertEqual(strip("<div>" * 40_000).cut[0], 5 * limit)


TAGS = ["div", "span", "p", "b", "a", "form", "ul", "li", "table", "tr", "td", "svg", "g", "select", "option", "noscript", "section", "em"]
CHILD = {"ul": ["li"], "table": ["tr"], "tr": ["td"], "select": ["option"], "p": ["span", "b", "em"], "span": ["b", "em"],
         "b": ["em", "span"], "em": ["b", "span"], "a": ["span"], "svg": ["g"], "g": ["g"], "option": [], "noscript": ["div", "span"]}
ATTRS = ["", ' class="comment"', ' class="x"', ' id="Comment-3"', ' class="x" class="comment"', ' class="&#99;omment"', ' title="a>b"', " class=comment"]
RAW = ["textarea", "script", "style", "title"]
JUNK = ["</ div>", "<!-->", "<?x>", "\0", '<div title="x>', "<div/>", "<g/>", "</p>", "<br/>", '<input class="comment">', "<img>"]
REMOVED_TAGS = {"form", "svg", "math"}


def soup(rng: random.Random) -> str:
    """Tag soup that is mostly nested, with now and then a wrong end tag, an unclosed element or junk."""
    out, stack, label = [], [], iter(range(10**6))
    for _ in range(rng.randint(5, 60)):
        r = rng.random()
        if r < 0.3 and len(stack) < 8:
            fits = CHILD.get(stack[-1], TAGS) if stack and rng.random() < 0.97 else TAGS
            if not fits:
                continue
            stack.append(rng.choice(fits))
            out.append(f"<{stack[-1]}{rng.choice(ATTRS)}>")
        elif r < 0.55 and stack:
            out.append(f"</{stack.pop() if rng.random() < 0.95 else rng.choice(TAGS)}>")
        elif r < 0.8:
            out.append(f" T{next(label)} ")
        elif r < 0.87 and not (stack and stack[-1] in ("ul", "table", "tr", "select", "option", "svg", "g")):
            name = rng.choice(RAW)
            out.append(f"<{name}{rng.choice(ATTRS)}>T{next(label)} </div> <b></{name}>")
        elif r < 0.93:
            out.append(f"<!-- T{next(label)} </div> -->")
        elif r > 0.98:
            out.append(rng.choice(JUNK))
    out += [f"</{t}>" for t in reversed(stack) if rng.random() < 0.9]
    return "".join(out)


def reference_kept(prefix: str) -> set[str]:
    """Which labels a page keeps, found without a token stack: drop comments, flatten raw text, then
    remove innermost matched pairs again and again; what is left open cuts at the first removed one."""
    def removed(name, attrs):
        attrs = re.sub(r"&#(\d+);", lambda m: chr(int(m[1])), attrs).lower()
        return name in REMOVED_TAGS or re.search(r"\b(class|id)=\"?[^\"]*comment", attrs) is not None

    s = re.sub(r"<!--.*?-->", "", prefix, flags=re.S)
    s = re.sub(r'"[^"]*"', lambda m: m[0].replace(">", " "), s)
    s = re.sub(r"<(textarea|script|style|title)([^>]*)>(.*?)</\1>", lambda m: f"<{m[1]}{m[2]}>{re.sub('[<>/]', ' ', m[3])}</{m[1]}>", s, flags=re.S)
    s = re.sub(r"<(br|img|input)\b[^>]*>|<\w+[^<>]*/>", "", s)
    while (after := re.sub(r"<(\w+)([^<>]*)>([^<>]*)</\1>", lambda m: "" if removed(m[1], m[2]) else m[3], s)) != s:
        s = after
    first = next((m.start() for m in re.finditer(r"<(\w+)([^<>]*)>", s) if removed(m[1], m[2])), len(s))
    return set(re.findall(r"T\d+", s[:first]))


class RuleBProperty(Base):
    def test_rB_on_random_tag_soup_the_kept_prefix_agrees_with_a_reference(self):
        # Plant: in strip_html, `hidden = 1 if element.removed else hidden` in place of counting (a nested removed element ends the outer removal).
        rng, started, regular, cut_late = random.Random(20261218), time.perf_counter(), 0, 0
        for n in range(3000):
            html = soup(rng)
            got = strip(html)
            prefix = html[:got.cut[0]] if got.cut else html
            with self.subTest(n=n, html=html):
                self.assertEqual(set(re.findall(r"T\d+", got.text)), reference_kept(prefix))
            regular += got.cut is None or got.cut[0] == len(html)
            cut_late += bool(got.cut) and got.cut[0] > len(html) // 2
        self.assertLess(time.perf_counter() - started, 2.0)
        self.assertGreater((regular, cut_late), (300, 300), "the generator makes enough long regular prefixes")


class DataDirectory(Base):
    def test_status_and_the_run_agree_about_the_frontier(self):
        # Plant: cmd_status skips store.saved_robots().
        code, out, _ = self.env.fetch()
        self.assertIn("the frontier is empty", out)
        self.assertIn("frontier: 0\n", self.env.run("status")[1])
        self.assertEqual(self.env.fetch("--max-pages", "1")[0], 0)
        env = Env(self)
        env.fetch("--max-pages", "2")
        self.assertIn("frontier: 4\n", env.run("status")[1], "B, C, D and E wait; the links robots.txt refuses do not")

    def test_a_directory_or_a_link_in_place_of_a_file_is_a_clean_refusal(self):
        # Plant: Store.check_files returns at once.
        for name in [*crawl.DATA_FILES, "pages", "pages/x.html.gz"]:
            for shape in ("directory", "link"):
                with self.subTest(name=name, shape=shape):
                    env = Env(self)
                    (env.data / "pages").mkdir(parents=True)
                    path = env.data / name
                    if path.is_dir():
                        path.rmdir()
                    if shape == "directory" and name != "pages":
                        path.mkdir()
                    elif shape == "directory":
                        path.write_text("")
                    else:
                        path.symlink_to(env.locks)
                    for cmd in ("fetch", "probe", "status"):
                        code, _, err = env.run(cmd)
                        self.assertEqual((code, env.site.requests), (2, []), err)
                        self.assertIn(Path(name).name, err)
                    self.assertEqual(env.run("clear-stop", "--reason", "x")[0], 2)

    def test_files_under_pages_that_the_index_does_not_list_stop_the_run(self):
        # Plant: Store.check_pages returns at once.
        self.assertEqual(self.env.fetch("--max-pages", "1")[0], 0)
        (self.env.data / "pages" / "stray.html.gz").write_bytes(b"x")
        self.site.requests.clear()
        self.assertEqual((self.env.fetch()[0], self.site.requests), (1, []))
        self.assertIn("pages/stray.html.gz", self.env.stop_record()["reason"])
        env = Env(self)
        self.assertEqual(env.fetch("--max-pages", "1")[0], 0)
        (env.data / "index.jsonl").write_text("")
        env.site.requests.clear()
        self.assertEqual((env.fetch()[0], env.site.requests), (1, []), "an emptied index does not fetch the saved pages again")

    def test_one_run_per_host_whatever_the_data_directory(self):
        # Plant: main takes only the lock of the data directory.
        path = crawl.host_lock_path(self.env.base, self.env.hooks())
        with open(path, "a") as held:
            fcntl.flock(held, fcntl.LOCK_EX | fcntl.LOCK_NB)
            code, _, err = self.env.run("fetch", "--window", "any", data=self.env.locks / "other")
        self.assertEqual((code, self.site.requests), (4, []))
        self.assertIn("this host", err)
        self.assertEqual(self.env.fetch("--max-pages", "1")[0], 0, "the lock is let go after a run")


RICH = ("<html><head><style>.x{color:red}</style><script>var secret=1;</script></head><body><h1>Title</h1>"
        "<ul><li>one</li><li>two</li></ul><table><tbody><tr><td>a</td>\n<td>b</td>\n<th>c</th></tr>"
        "<tr><td>d</td><td>e</td></tr></tbody></table><p>para &amp; more <b>bold</b></p></body></html>")
DAYS = 86400


class GetCommand(Base):
    def setUp(self):
        super().setUp()
        for i in range(25):
            self.site.pages[f"{PREFIX}P{i}"] = page(title=f"P{i}")

    def get(self, *names: str, opts: tuple[str, ...] = ()):
        return self.env.run("get", *opts, *names)

    def page_requests(self) -> list[str]:
        return [p for p in self.site.paths() if p.startswith(PREFIX)]

    def test_get_one_name_makes_exactly_two_requests_the_interval_apart(self):
        # Plants: get_pages calls self.fetch() after the names; the run does not read robots.txt first; the pace is not the interval.
        code, out, _ = self.get("A")
        self.assertEqual((code, self.site.paths()), (0, ["/robots.txt", PREFIX + "A"]))
        self.assertGreaterEqual(gaps(self.site)[0], 61)
        self.assertEqual(self.env.clock.sleeps[0], 61, "the first request waits the whole interval too")
        saved = self.env.data.resolve() / "pages" / (hashlib.sha1((self.env.base + PREFIX + "A").encode()).hexdigest() + ".html.gz")
        self.assertIn(f"saved: {saved} ", out)
        self.assertRegex(out, r"\d+ bytes, 0 elements removed, whole")
        self.assertEqual(self.env.indexed(), [self.env.base + PREFIX + "A"])
        self.assertIsNone(self.env.stop_record())

    def test_get_takes_at_most_five_names_and_refuses_the_sixth_before_any_request(self):
        # Plant: GET_MAX_PER_RUN is 6, or the check is dropped.
        code, _, err = self.get("P0", "P1", "P2", "P3", "P4", "P5")
        self.assertEqual((code, self.site.requests), (2, []))
        self.assertIn("at most 5", err)
        self.assertEqual(self.get("P0", "P1", "P2", "P3", "P4")[0], 0)
        self.assertEqual(len(self.page_requests()), 5)

    def test_get_makes_at_most_20_page_requests_in_24_hours_counting_every_command(self):
        # Plants: the count ignores what fetch requested; it counts all time and not the last 24 hours; GET_MAX_PER_DAY is 21.
        self.assertEqual(self.env.fetch("--max-pages", "3")[0], 0)
        for names in (("P0", "P1", "P2", "P3", "P4"), ("P5", "P6", "P7", "P8", "P9"), ("P10", "P11", "P12", "P13", "P14"), ("P15", "P16")):
            self.assertEqual(self.get(*names)[0], 0)
        self.assertEqual(len(self.page_requests()), 20)
        before = len(self.site.requests)
        code, _, err = self.get("P17")
        self.assertEqual((code, len(self.site.requests)), (2, before), "the 21st request is refused before any request")
        self.assertIn("allowed from", err)
        self.assertIsNone(self.env.stop_record(), "a refusal by the limit is not a stop")
        self.env.clock.advance(DAYS)
        self.assertEqual(self.get("P17")[0], 0)
        self.assertEqual(len(self.site.requests), before + 2, "robots.txt and the page")

    def test_get_counts_the_index_lines_when_requests_log_is_gone(self):
        # Plant: get_pages and Crawler.get count requests.log only (recent_page_requests returns the log's times).
        for names in (("P0", "P1", "P2", "P3", "P4"), ("P5", "P6", "P7", "P8", "P9"), ("P10", "P11", "P12", "P13", "P14"), ("P15", "P16", "P17", "P18", "P19")):
            self.assertEqual(self.get(*names)[0], 0)
        self.assertEqual(len(self.env.indexed()), 20)
        (self.env.data / "requests.log").unlink()
        before = len(self.site.requests)
        code, _, err = self.get("P20")
        self.assertEqual((code, len(self.site.requests)), (2, before), "20 index lines in the last 24 hours, so no request")
        self.assertIn("allowed from", err)
        self.env.clock.advance(DAYS)
        self.assertEqual(self.get("P20")[0], 0)
        self.assertEqual(len(self.site.requests), before + 2, "robots.txt and the page, a day later")

    def test_get_does_not_ask_again_for_a_name_that_gave_404_or_410_until_a_week_has_passed(self):
        # Plants: get_pages puts such a name in todo again; --refresh skips the age of the record.
        self.site.pages[PREFIX + "Gone"] = Page("gone", 410)
        for name, status in (("Nowhere", 404), ("Gone", 410)):
            self.assertEqual(self.get(name)[0], 0)
            before = len(self.site.requests)
            code, out, _ = self.get(name)
            self.assertEqual((code, len(self.site.requests)), (0, before), "no request, not even robots.txt")
            self.assertIn(f"{status}: {self.env.base}{PREFIX}{name} (recorded ", out)
            self.assertIn("no request", out)
            self.assertEqual(self.get(name, opts=("--refresh",))[1:], (out, ""), "--refresh of a young record changes nothing")
            self.assertEqual(len(self.site.requests), before)
        self.env.clock.advance(7 * DAYS)
        before = len(self.site.requests)
        code, out, _ = self.get("Nowhere", opts=("--refresh",))
        self.assertEqual((code, self.site.paths()[before:]), (0, ["/robots.txt", PREFIX + "Nowhere"]))
        self.assertIn("404: ", out)
        self.assertEqual(self.get("Gone")[0], 0, "without --refresh the old record still holds")
        self.assertEqual(len(self.site.requests), before + 2)

    def test_get_prints_what_a_redirected_name_led_to_without_asking_again(self):
        # Plants: Crawler.follow does not write the redirect line of events.log; recorded_answer ignores the target's record;
        # a redirect record is asked again.
        base = self.env.base + PREFIX
        self.site.pages[PREFIX + "R"] = Page("", 301, headers={"Location": PREFIX + "P1"})
        self.site.pages[PREFIX + "R2"] = Page("", 302, headers={"Location": PREFIX + "P1"})
        self.site.pages[PREFIX + "RM"] = Page("", 301, headers={"Location": PREFIX + "Missing"})
        self.assertEqual(self.get("R")[0], 0)
        self.assertEqual(self.get("R2")[0], 0)
        self.assertEqual(self.get("RM")[0], 0)
        self.assertIn(f"redirect\t{base}R\t{base}P1\n", (self.env.data / "events.log").read_text())
        before = len(self.site.requests)
        saved = self.env.data.resolve() / "pages" / (hashlib.sha1((base + "P1").encode()).hexdigest() + ".html.gz")
        for name in ("R", "R2"):
            code, out, _ = self.get(name)
            self.assertEqual(code, 0)
            self.assertIn(f"already saved: {saved} ", out)
        code, out, _ = self.get("RM")
        self.assertIn(f"404: {base}Missing ", out)
        self.assertEqual(len(self.site.requests), before, "no request for any of the three")
        self.env.clock.advance(7 * DAYS)
        code, _, _ = self.get("R", opts=("--refresh",))
        self.assertEqual((code, self.site.paths()[before:]), (0, ["/robots.txt", PREFIX + "R"]), "the target is saved already")

    def test_get_stops_inside_the_run_when_a_redirect_would_pass_the_daily_limit(self):
        # Plant: Crawler.get does not count while daily_cap is set.
        self.site.pages[PREFIX + "R"] = Page("", 301, headers={"Location": PREFIX + "P24"})
        self.assertEqual(self.env.fetch("--max-pages", "3")[0], 0)
        for names in (("P0", "P1", "P2", "P3", "P4"), ("P5", "P6", "P7", "P8", "P9"), ("P10", "P11", "P12", "P13", "P14"), ("P15",)):
            self.assertEqual(self.get(*names)[0], 0)
        code, out, _ = self.get("R")
        self.assertEqual(code, 0)
        self.assertEqual(self.page_requests()[-1], PREFIX + "R", "the redirect target would have been the 21st request")
        self.assertEqual(len(self.page_requests()), 20)
        self.assertIn("24 hours reached", out)

    def test_get_does_not_request_a_saved_page_again(self):
        # Plant: get_pages skips the check of the saved records.
        self.assertEqual(self.get("A")[0], 0)
        before = len(self.site.requests)
        code, out, _ = self.get("A", "/dominiondeck/A".join([self.env.base, ""]))
        self.assertEqual((code, len(self.site.requests)), (0, before), "no request at all, not even robots.txt")
        self.assertEqual(out.count("already saved: "), 1)
        self.assertIn(".html.gz", out)

    def test_get_refresh_needs_a_copy_seven_days_old_and_keeps_the_index_readable(self):
        # Plants: the age is not checked; Crawler.__init__ reads every index line and not the last one of each URL.
        self.assertEqual(self.get("A")[0], 0)
        before = len(self.site.requests)
        self.env.clock.advance(6.9 * DAYS)
        code, _, err = self.get("A", opts=("--refresh",))
        self.assertEqual((code, len(self.site.requests)), (2, before))
        self.assertIn("at least 7 days", err)
        self.env.clock.advance(0.1 * DAYS)
        self.site.pages[PREFIX + "A"] = page(title="A again")
        code, out, _ = self.get("A", opts=("--refresh",))
        self.assertEqual((code, self.site.paths()[before:]), (0, ["/robots.txt", PREFIX + "A"]))
        self.assertIn("saved: ", out)
        self.assertEqual(self.env.indexed(), [self.env.base + PREFIX + "A"] * 2)
        self.assertIn("A again", self.env.saved_text(PREFIX + "A"))
        code, out, _ = self.env.run("status")
        self.assertEqual(code, 0)
        self.assertIn("index: saved 1\n", out)
        self.assertEqual(self.get("A")[0], 0, "a later run reads the refreshed page and its index")

    def test_get_refuses_what_the_crawl_would_not_request_before_any_request(self):
        # Plants: page_url drops one of its checks: the query, the `::`, the prefix, the excluded names, the host.
        names = ["A?cmd=edit", "Foo/::attach", "::cmd/list", ":Config", "コメント/X", "Comments/X", "../other/Page", "A#top", "", "  ",
                 self.env.base + "/other/Page", self.env.base + PREFIX + "A?cmd=edit", self.env.base + PREFIX + "Foo/%3A%3Aattach",
                 f"{self.env.other.base}{PREFIX}Z", "ftp://x" + PREFIX + "A", self.env.base + PREFIX + "img/pic.png", "."]
        for name in names:
            with self.subTest(name):
                code, _, err = self.get(name)
                self.assertEqual((code, self.site.requests, self.other_requests()), (2, [], []), err)
                self.assertIsNone(self.env.stop_record())
        self.assertEqual(self.get("A", "?")[0], 2, "one bad name refuses the whole run")
        self.assertEqual(self.site.requests, [])

    def other_requests(self):
        return self.env.other.requests

    def test_get_does_not_request_what_robots_txt_forbids_and_writes_no_stop_record(self):
        # Plant: get_pages requests without asking eligible().
        self.site.pages["/robots.txt"].body += "Disallow: /dominiondeck/Secret\n"
        code, out, _ = self.get("Secret", "A")
        self.assertEqual((code, self.site.paths()), (0, ["/robots.txt", PREFIX + "A"]))
        self.assertIn("not requested: robots.txt does not allow", out)
        self.assertIsNone(self.env.stop_record())

    def test_get_percent_encodes_a_japanese_title_as_the_server_expects(self):
        # Plant: the title is sent as it is, or in lower-case hexadecimal.
        from urllib.parse import quote
        title = "鍛冶屋/変種"
        path = PREFIX + quote(title)
        self.site.pages[path] = page(title="smithy")
        self.assertEqual(self.get(title)[0], 0)
        self.assertEqual(self.site.paths(), ["/robots.txt", path])
        self.assertEqual(self.env.indexed(), [self.env.base + path])
        before = len(self.site.requests)
        self.assertEqual(self.get(self.env.base + path)[0], 0)
        self.assertEqual(len(self.site.requests), before, "the title and its URL are one page")

    def test_get_follows_no_link_of_the_page_it_fetched(self):
        # Plant: fetch_one(url) admits the links and get_pages drains the queue.
        self.assertEqual(self.get("A")[0], 0)
        self.assertEqual(self.site.paths(), ["/robots.txt", PREFIX + "A"], "A links to C and to the top page")
        self.assertEqual(self.get("B")[0], 0)
        self.assertEqual(self.site.paths(), ["/robots.txt", PREFIX + "A", "/robots.txt", PREFIX + "B"])

    def test_get_prints_the_404_and_records_it(self):
        code, out, _ = self.get("Nowhere")
        self.assertEqual(code, 0)
        self.assertIn(f"404: {self.env.base}{PREFIX}Nowhere", out)
        self.assertEqual(self.env.indexed(), [self.env.base + PREFIX + "Nowhere"])
        self.assertFalse((self.env.data / "pages").exists())

    def test_get_with_a_stop_record_makes_no_request(self):
        # Plant: neither main nor Crawler.get looks for the stop record when the command is get (each alone is covered by the other).
        self.env.data.mkdir(parents=True)
        (self.env.data / "stop.json").write_text('{"time": "t", "reason": "r"}')
        code, _, err = self.get("A")
        self.assertEqual((code, self.site.requests), (3, []))
        self.assertIn("clear-stop is for the human", err)

    def test_a_refusal_with_cf_mitigated_and_retry_after_is_recorded_and_blocks_the_next_get(self):
        # Plants: Crawler.seen drops a header; a Stop is raised without seen; the value is not cut or not cleaned.
        self.site.pages[PREFIX + "A"] = Page("denied", 429, headers={"cf-mitigated": "ché" + "a" * 150, "Retry-After": "120"})
        code, _, err = self.get("A")
        self.assertEqual(code, 1)
        record = self.env.stop_record()
        self.assertEqual((record["status"], record["retry_after"], record["cf_mitigated"]), (429, "120", "ch?" + "a" * 97))
        self.assertIn("(status 429, cf-mitigated: ch?aaa", err)
        self.assertIn("Retry-After: 120)", err)
        before = len(self.site.requests)
        self.assertEqual((self.get("B")[0], len(self.site.requests)), (3, before))
        status = self.env.run("status")[1]
        self.assertIn("status 429", status)
        self.assertIn("Retry-After: 120", status)
        self.assertIn("cf-mitigated: ch?aaa", status)

    def test_a_refusal_without_those_headers_records_the_status_and_nulls(self):
        self.site.pages[PREFIX + "A"] = Page("down", 503)
        self.assertEqual(self.get("A")[0], 1)
        record = self.env.stop_record()
        self.assertEqual((record["status"], record["cf_mitigated"], record["retry_after"]), (503, None, None))
        self.assertIn("(status 503)", self.env.run("status")[1])
        env = Env(self)
        env.site.pages["/robots.txt"] = Page("<html></html>", 200, ctype="text/html")
        self.assertEqual(env.run("probe")[0], 1)
        self.assertEqual(env.stop_record()["status"], 200, "any refused response keeps its status")

    def test_a_stop_that_no_response_caused_records_no_response(self):
        env = Env(self)
        env.site.pages["/robots.txt"].body += "Crawl-delay: 700\n"
        self.assertEqual(env.fetch()[0], 1)
        self.assertEqual(set(env.stop_record()), {"time", "reason"})

    def test_the_interval_floor_is_30_and_the_default_60_for_every_command_that_asks(self):
        # Plants: MIN_INTERVAL is 5 or 29; DEFAULT_INTERVAL is 10 or is set on one command only.
        self.assertEqual((crawl.MIN_INTERVAL, crawl.DEFAULT_INTERVAL), (30, 60))
        parse = crawl.build_parser().parse_args
        for argv in (["probe"], ["fetch"], ["get", "A"]):
            self.assertEqual(parse(argv).interval, 60, argv)
        for cmd in ("get A", "fetch", "probe"):
            for bad in ("10", "29", "29.99"):
                code, _, err = self.env.run(*cmd.split(), "--interval", bad)
                self.assertEqual((code, self.site.requests), (2, []), (cmd, bad))
                self.assertIn("at least 30", err)
        self.assertEqual(self.get("A", opts=("--interval", "30"))[0], 0)
        self.assertEqual(self.env.clock.sleeps[0], 31, "30 and the jitter of the fake clock")


class TextCommand(Base):
    def saved(self, body: str = RICH):
        self.site.pages[PREFIX + "A"] = Page(body)
        self.assertEqual(self.env.run("get", "A")[0], 0)
        self.site.requests.clear()

    def test_text_writes_readable_lines_without_scripts_and_with_a_row_on_one_line(self):
        # Plants: NOT_TEXT does not drop script and style; a cell marker is a line break; a heading or a list item shares a line.
        self.saved()
        code, out, err = self.env.run("text", "A")
        self.assertEqual((code, err), (0, ""))
        path = self.env.data.resolve() / "text" / out.split("\t")[0].rsplit("/", 1)[1]
        self.assertTrue(out.startswith(str(path)), out)
        text = path.read_text(encoding="utf-8")
        self.assertEqual(text, "Title\none\ntwo\na | b | c\nd | e\npara & more bold\n")
        self.assertEqual(out.rstrip().split("\t")[1], f"{len(text)} characters")

    def test_text_keeps_every_file_in_its_folder_whatever_the_title(self):
        # Plant: text_name's title is the raw unquoted path, uncleaned and uncut (the check that fails is the one named by `self.fail`).
        names = ["Sub/Page", "..c", ".hidden", "\u3042" * 300, "a" * 400]
        for name in names:
            self.site.pages[PREFIX + quote(name)] = page(title="t")
        self.assertEqual(self.env.run("get", *names)[0], 0)
        folder = self.env.data.resolve() / "text"
        for name in names:
            try:
                code, out, err = self.env.run("text", name)
            except OSError as e:
                self.fail(f"text could not write the file for {name[:12]!r} ({len(name)} characters): {e}")
            self.assertEqual((code, err), (0, ""))
        found = sorted(folder.rglob("*"))
        self.assertEqual(len(found), len(names), "one file for each name, nothing else")
        for path in found:
            self.assertTrue(path.is_file() and path.parent == folder, f"{path} is not a file directly in text/")
            self.assertLessEqual(len(path.name.encode()), 255)
        self.assertEqual([p.name for p in self.env.data.resolve().iterdir() if p.is_dir()].count("text"), 1)

    def test_text_works_with_a_stop_record_and_makes_no_request(self):
        # Plants: cmd_text takes the host lock or asks for the stop record; it builds a Crawler.
        self.saved()
        (self.env.data / "stop.json").write_text('{"time": "t", "reason": "r"}')
        with open(crawl.host_lock_path(self.env.base, self.env.hooks()), "a") as held:
            fcntl.flock(held, fcntl.LOCK_EX | fcntl.LOCK_NB)
            code, out, _ = self.env.run("text", self.env.base + PREFIX + "A")
        self.assertEqual((code, self.site.requests, self.env.other.requests), (0, [], []))
        self.assertIn("characters", out)

    def test_text_of_a_page_that_is_not_saved_says_so_and_keeps_going(self):
        self.saved()
        code, out, err = self.env.run("text", "Nowhere", "A")
        self.assertEqual((code, self.site.requests), (2, []))
        self.assertIn("is not saved; get it first", err)
        self.assertIn("characters", out, "the saved name is still written")

    def test_text_refuses_a_name_the_crawl_would_not_request(self):
        code, _, err = self.env.run("text", "A?x=1")
        self.assertEqual((code, self.site.requests), (2, []))
        self.assertIn("not a page title", err)

    def test_text_reads_nothing_it_cannot_check(self):
        self.saved()
        (self.env.data / "index.jsonl").write_text("not json\n")
        code, _, err = self.env.run("text", "A")
        self.assertEqual(code, 2)
        self.assertIn("index.jsonl", err)

    def test_page_text_cases(self):
        cases = {"<p>a</p><p>b</p>": "a\nb\n", "x<br>y": "x\ny\n", "<td>1</td><td></td><td>3</td>": "1 |  | 3\n",
                 "<tr><td>1</td><td></td></tr>": "1\n", "<script>a<b</script>t<style>p{}</style>": "t\n", "": "",
                 "<h2>H</h2>text": "H\ntext\n", "<pre>a  b</pre>": "a b\n", "&lt;b&gt;": "<b>\n"}
        for markup, want in cases.items():
            with self.subTest(markup):
                self.assertEqual(crawl.page_text(markup), want)


DATE = '<span class="comment_date">2020-01-01</span>'


class CommentNames(Base):
    """In-page comments of the wiki's older form keep their text and lose the name and the date."""

    def test_the_name_goes_with_the_date_and_the_text_with_its_separator_stays(self):
        # Plants: the name is not removed (drop_name_before_date returns False); the first separator is used, not the last; the
        # search takes in the text of nested elements; a missing separator removes the whole parent's text; a name that is empty is
        # counted; the word is "comment" and not "comment_date".
        cases = {  # html: (the text kept, the names removed)
            f"<ul><li>Rule holds. -- Bob {DATE}</li></ul>": ("<ul><li>Rule holds. -- </li></ul>", 1),
            f'<ul><li>Rule holds. -- <a href="/dominiondeck/Bob">Bob</a> {DATE}</li></ul>': ("<ul><li>Rule holds. -- </li></ul>", 1),
            f"<ul><li>Rule holds. -- <b>Bob <i>x</i></b> and <u>y</u> {DATE}</li></ul>": ("<ul><li>Rule holds. -- </li></ul>", 1),
            f"<ul><li>Rule holds. -- {DATE}</li></ul>": ("<ul><li>Rule holds. -- </li></ul>", 0),
            f"<ul><li>Rule holds. --  {DATE}</li></ul>": ("<ul><li>Rule holds. --  </li></ul>", 0),
            f"<ul><li>a -- b -- Bob {DATE}</li></ul>": ("<ul><li>a -- b -- </li></ul>", 1),
            f"<ul><li>Bob {DATE}</li></ul>": ("<ul><li>Bob </li></ul>", 0),
            "<ul><li>a -- b</li><li>c -- d -- e</li></ul>": ("<ul><li>a -- b</li><li>c -- d -- e</li></ul>", 0),
            f"<p>Rule holds. -- Bob {DATE}</p>": ("<p>Rule holds. -- </p>", 1),
            f"<p>Bob {DATE}</p>": ("<p>Bob </p>", 0),
            f"<ul><li><b>a -- b</b> Bob {DATE}</li></ul>": ("<ul><li><b>a -- b</b> Bob </li></ul>", 0),
            f"<ul><li>a -- Bob {DATE} tail</li></ul>": ("<ul><li>a --  tail</li></ul>", 1),
            '<ul><li>a -- Bob <span id="Comment_Date_3">d</span></li></ul>': ("<ul><li>a -- </li></ul>", 1),
            '<ul><li>a -- Bob <span class="comment_x">d</span></li></ul>': ("<ul><li>a -- Bob </li></ul>", 0),
            f"<ul><li>a -- Bob {DATE}</li><li>b -- Eve {DATE}</li><li>c {DATE}</li></ul>": ("<ul><li>a -- </li><li>b -- </li><li>c </li></ul>", 2),
            '<ul><li>a -- Bob <br class="comment_date"></li></ul>': ("<ul><li>a -- </li></ul>", 1),
            f"<ul><li>a -- <span><b>x</b> -- Bob {DATE}</span></li></ul>": ("<ul><li>a -- <span><b>x</b> -- </span></li></ul>", 1),
            f"<ul><li>a<b> -- </b>Bob {DATE}</li></ul>": ("<ul><li>a<b> -- </b>Bob </li></ul>", 0),
        }
        for html, (kept, names) in cases.items():
            with self.subTest(html):
                got = strip(html)
                self.assertEqual((got.text, got.names_removed, got.cut), (kept, names, None))
                if names:
                    self.assertNotIn("Bob", got.text)
                self.assertNotIn("Eve", got.text)

    def test_what_is_removed_is_counted_and_the_links_of_a_removed_name_are_not_followed(self):
        # Plants: the links are not cut back to what they were before the name; the date is not counted as a removed element.
        html = (f'<ul><li><a href="/dominiondeck/Kept">k</a> t -- <a href="/dominiondeck/Bob">Bob</a> {DATE}</li>'
                f'<li>u -- <a href="/dominiondeck/Eve">Eve</a> {DATE}</li><li><a href="/dominiondeck/Also">a</a></li></ul>')
        got = strip(html)
        self.assertEqual(got.links, ("/dominiondeck/Kept", "/dominiondeck/Also"))
        self.assertEqual((got.removed, got.names_removed), (2, 2))

    def test_the_comment_plugins_form_and_items_are_removed_as_before_and_a_date_inside_them_names_nothing(self):
        # Plants: names are counted for a date inside a removed element; the comment elements stop being removed. (`removed` counts every
        # element that goes, one inside another too.)
        cases = {
            f'<div class="pcmt"><ul><li>x -- Bob {DATE}</li></ul></div>k': ("k", 2, 0),
            f'<div id="comment_box"><form action="/x"><input name="m"></form><ul><li>x -- Bob {DATE}</li></ul></div>k': ("k", 3, 0),
            f"<form><ul><li>x -- Bob {DATE}</li></ul></form>k": ("k", 2, 0),
            f'<ul><li>x -- Bob {DATE}</li><li class="comment">y -- Eve {DATE}</li></ul>': ("<ul><li>x -- </li></ul>", 3, 1),
        }
        for html, (kept, removed, names) in cases.items():
            with self.subTest(html):
                got = strip(html)
                self.assertEqual((got.text, got.removed, got.names_removed, got.cut), (kept, removed, names, None))

    def test_a_regular_page_is_not_cut_by_any_of_this(self):
        # Plants: drop_name_before_date never runs; the page is cut (to_end) or an end tag no longer matches after a span is removed.
        body = (f'<html><head><title>t</title></head><body><h1>H</h1><ul><li>a -- <a href="/dominiondeck/Bob">Bob</a> {DATE}</li>'
                f"<li>b -- <b>Eve</b> {DATE}</li></ul><p>after</p></body></html>")
        got = strip(body)
        self.assertEqual((got.cut, got.to_end, got.names_removed), (None, False, 2))
        self.assertEqual(got.text, "<html><head><title>t</title></head><body><h1>H</h1><ul><li>a -- </li><li>b -- </li></ul><p>after</p></body></html>")

    def test_get_records_the_names_and_status_and_the_get_line_print_them(self):
        # Plants: the record has no counter; status leaves the line out; the get line does not tell.
        self.site.pages[PREFIX + "A"] = Page(f"<html><body><ul><li>a -- Bob {DATE}</li><li>b -- Eve {DATE}</li></ul></body></html>")
        code, out, err = self.env.run("get", "A")
        self.assertEqual((code, err), (0, ""))
        self.assertIn("2 elements removed, 2 names removed, whole", out)
        self.assertEqual(json.loads((self.env.data / "index.jsonl").read_text())["names_removed"], 2)
        self.assertEqual(self.env.saved_text(PREFIX + "A"), "<html><body><ul><li>a -- </li><li>b -- </li></ul></body></html>")
        self.assertIn("comment names: 2 removed with their dates\n", self.env.run("status")[1])


    def test_a_span_that_is_not_surely_a_name_is_kept_and_counted(self):
        # Plants: the span is cut at a block element again (the old out[i:] cut with no check of the elements); NAME_MAX is dropped;
        # the unsure counter is not added to; a link of the kept span is cut from `links`; the text is measured with its tags.
        cases = {  # html: (the text kept, links, the unsure count, the names removed)
            f'<div id="body">intro -- aside <h2>Sec</h2><p>para one</p><a href="/Other">link</a><p>para two</p><ul><li>c</li></ul>{DATE}<p>tail</p></div>':
                ('<div id="body">intro -- aside <h2>Sec</h2><p>para one</p><a href="/Other">link</a><p>para two</p><ul><li>c</li></ul><p>tail</p></div>',
                 ("/Other",), 1, 0),
            f"<div>x -- y <p>real para</p><p>second</p>{DATE}</div>": ("<div>x -- y <p>real para</p><p>second</p></div>", (), 1, 0),
            f"<ul><li>a -- b<ul><li>child</li></ul>{DATE}</li></ul>": ("<ul><li>a -- b<ul><li>child</li></ul></li></ul>", (), 1, 0),
            f'<ul><li><a href="/dominiondeck/Before">x</a> t -- <a href="/dominiondeck/N">N</a><p>q</p>{DATE}</li></ul>':
                ('<ul><li><a href="/dominiondeck/Before">x</a> t -- <a href="/dominiondeck/N">N</a><p>q</p></li></ul>',
                 ("/dominiondeck/Before", "/dominiondeck/N"), 1, 0),
            f"<ul><li>a -- Bob<br>{DATE}</li></ul>": ("<ul><li>a -- Bob<br></li></ul>", (), 1, 0),
            f"<ul><li>a -- Bob<img src=\"x.png\">{DATE}</li></ul>": ('<ul><li>a -- Bob<img src="x.png"></li></ul>', (), 1, 0),
            f"<ul><li>a -- {'n' * 41} {DATE}</li></ul>": (f"<ul><li>a -- {'n' * 41} </li></ul>", (), 1, 0),
            f"<ul><li>a -- <b>{'n' * 30}</b> <i>{'m' * 11}</i>{DATE}</li></ul>": (f"<ul><li>a -- <b>{'n' * 30}</b> <i>{'m' * 11}</i></li></ul>", (), 1, 0),
            f"<ul><li>a -- <b>{'n' * 20}</b> <i>{'m' * 19}</i>{DATE}</li></ul>": ("<ul><li>a -- </li></ul>", (), 0, 1),  # 40 with the space
            f"<ul><li>a -- {'n' * 40}{DATE}</li></ul>": ("<ul><li>a -- </li></ul>", (), 0, 1),
            f"<ul><li>a -- {'n' * 20}   \n  {'m' * 19}{DATE}</li></ul>": ("<ul><li>a -- </li></ul>", (), 0, 1),  # whitespace collapsed: 40
            "<ul><li>Rule x -- see below. Rule y holds. " + DATE + "</li></ul>": ("<ul><li>Rule x -- </li></ul>", (), 0, 1),  # the known limit
            f"<ul><li>Rule x -- see below. {'Rule y holds. ' * 4}{DATE}</li></ul>": (f"<ul><li>Rule x -- see below. {'Rule y holds. ' * 4}</li></ul>", (), 1, 0),
            f"<ul><li>a -- <hr>{DATE}</li></ul>": ("<ul><li>a -- <hr></li></ul>", (), 0, 0),  # no text: not a name, not counted
        }
        for html, (kept, links, unsure, names) in cases.items():
            with self.subTest(html[:80]):
                got = strip(html)
                self.assertEqual((got.text, got.links, got.names_unsure, got.names_removed, got.cut), (kept, links, unsure, names, None))

    def test_the_inline_elements_a_name_may_hold_and_the_others_that_end_the_rule(self):
        # Plants: an element is dropped from NAME_INLINE or one is added to it (a heading, p, div, br, img, ul).
        for tag in "a b strong i em span small font u s del ins code".split():
            with self.subTest(tag):
                got = strip(f"<ul><li>t -- <{tag}>Bob</{tag}> {DATE}</li></ul>")
                self.assertEqual((got.text, got.names_removed, got.names_unsure), ("<ul><li>t -- </li></ul>", 1, 0))
        for tag in ("p", "div", "h3", "blockquote", "pre", "ul"):
            with self.subTest(tag):
                inner = "<li>Bob</li>" if tag == "ul" else "Bob"
                got = strip(f"<div>t -- <{tag}>{inner}</{tag}> {DATE}</div>")
                self.assertEqual((got.text, got.names_removed, got.names_unsure), (f"<div>t -- <{tag}>{inner}</{tag}> </div>", 0, 1))

    def test_the_separator_forms(self):
        # Plants: the pattern is the old exact " -- "; the lookbehind is dropped (a-- b); &nbsp; or U+00A0 or the newline is not taken;
        # the end of the text chunk is not an end (text --<a>); a run of three hyphens counts.
        cases = {  # html: (the text kept, names removed)
            f"<ul><li>ruling -- Bob {DATE}</li></ul>": ("<ul><li>ruling -- </li></ul>", 1),
            f"<ul><li>ruling\n-- Bob {DATE}</li></ul>": ("<ul><li>ruling\n-- </li></ul>", 1),
            f"<ul><li>ruling&nbsp;--&nbsp;Bob {DATE}</li></ul>": ("<ul><li>ruling&nbsp;--&nbsp;</li></ul>", 1),
            f"<ul><li>ruling\u00a0--\u00a0Bob {DATE}</li></ul>": ("<ul><li>ruling\u00a0--\u00a0</li></ul>", 1),
            f"<ul><li>ruling&nbsp;-- Bob {DATE}</li></ul>": ("<ul><li>ruling&nbsp;-- </li></ul>", 1),
            f'<ul><li>ruling --<a href="/dominiondeck/Bob">Bob</a> {DATE}</li></ul>': ("<ul><li>ruling --</li></ul>", 1),
            f"<ul><li>ruling --\nBob {DATE}</li></ul>": ("<ul><li>ruling --\n</li></ul>", 1),
            f"<ul><li><b>x</b>-- Bob {DATE}</li></ul>": ("<ul><li><b>x</b>-- </li></ul>", 1),
            f"<ul><li>ruling --Bob {DATE}</li></ul>": (f"<ul><li>ruling --Bob </li></ul>", 0),
            f"<ul><li>ruling--Bob {DATE}</li></ul>": ("<ul><li>ruling--Bob </li></ul>", 0),
            f"<ul><li>ruling-- Bob {DATE}</li></ul>": ("<ul><li>ruling-- Bob </li></ul>", 0),
            f"<ul><li>a--b Bob {DATE}</li></ul>": ("<ul><li>a--b Bob </li></ul>", 0),
            f"<ul><li>ruling --- Bob {DATE}</li></ul>": ("<ul><li>ruling --- Bob </li></ul>", 0),
            f"<ul><li>ruling &#45;&#45; Bob {DATE}</li></ul>": ("<ul><li>ruling &#45;&#45; Bob </li></ul>", 0),
        }
        for html, (kept, names) in cases.items():
            with self.subTest(html):
                got = strip(html)
                self.assertEqual((got.text, got.names_removed, got.names_unsure, got.cut), (kept, names, 0, None))

    def test_a_date_inside_the_names_own_wrapper_is_counted_and_one_removed_by_a_selector_is_not_a_date(self):
        # Plants: the inline-parent case is not counted; it is counted for an inline parent that holds no text and has no separator
        # anywhere before it; a strip.json selector starts to take a name with its element.
        cases = {  # html: (the text kept, the unsure count)
            f"<ul><li>t -- <b>Bob {DATE}</b></li></ul>": ("<ul><li>t -- <b>Bob </b></li></ul>", 1),
            f'<ul><li>t -- <a href="/dominiondeck/Bob">Bob {DATE}</a></li></ul>': ('<ul><li>t -- <a href="/dominiondeck/Bob">Bob </a></li></ul>', 1),
            f"<ul><li>t -- <b>{DATE}</b></li></ul>": ("<ul><li>t -- <b></b></li></ul>", 1),  # was 0: a separator stands before it
            f"<ul><li><b>a -- b</b> Bob {DATE}</li></ul>": ("<ul><li><b>a -- b</b> Bob </li></ul>", 1),  # was 0: same
            f"<ul><li>Bob <b>{DATE}</b></li></ul>": ("<ul><li>Bob <b></b></li></ul>", 0),  # no separator anywhere before it
        }
        for html, (kept, unsure) in cases.items():
            with self.subTest(html):
                got = strip(html)
                self.assertEqual((got.text, got.names_removed, got.names_unsure), (kept, 0, unsure))
        got = strip('<ul><li>t -- Bob <span class="when">d</span></li></ul>', [("span", "", "when")])
        self.assertEqual((got.text, got.removed, got.names_removed, got.names_unsure), ("<ul><li>t -- Bob </li></ul>", 1, 0, 0))

    def test_a_separator_before_the_date_anywhere_in_its_nearest_block_is_counted_when_no_name_is_removed(self):
        # Plants: the counter looks only at the owner's own text (the review's three inputs give 0); the flag is set for the
        # enclosing blocks too, or only for the nearest element and not its block; the flag is not reset by a removed date; a name
        # that was removed is counted again; a block with no separator before the date is counted.
        cases = {  # html: (the text kept, links, the unsure count, the names removed)
            f"<ul><li>t -- Bob <i>{DATE}</i></li></ul>": ("<ul><li>t -- Bob <i></i></li></ul>", (), 1, 0),
            f'<ul><li>t -- <a href="/n">Bob</a> <small>{DATE}</small></li></ul>': ('<ul><li>t -- <a href="/n">Bob</a> <small></small></li></ul>', ("/n",), 1, 0),
            f"<ul><li><span>t -- Bob</span> {DATE}</li></ul>": ("<ul><li><span>t -- Bob</span> </li></ul>", (), 1, 0),
            f"<ul><li><b><i>t -- Bob</i></b> <u>{DATE}</u></li></ul>": ("<ul><li><b><i>t -- Bob</i></b> <u></u></li></ul>", (), 1, 0),
            f"<ul><li>t -- <i><b>{DATE}</b></i></li></ul>": ("<ul><li>t -- <i><b></b></i></li></ul>", (), 1, 0),  # an empty name in a wrapper
            f"<table><tr><td>t -- <b>Bob</b> <small>{DATE}</small></td><td>x</td></tr></table>": ("<table><tr><td>t -- <b>Bob</b> <small></small></td><td>x</td></tr></table>", (), 1, 0),
            f"<ul><li>t -- Bob <i>{DATE}</i> c <i>{DATE}</i></li></ul>": ("<ul><li>t -- Bob <i></i> c <i></i></li></ul>", (), 1, 0),  # the second has none since the first
            f"<ul><li>t -- <b>Bob</b> {DATE}</li></ul>": ("<ul><li>t -- </li></ul>", (), 0, 1),  # removed: not counted as well
            f"<ul><li>t -- {DATE}</li></ul>": ("<ul><li>t -- </li></ul>", (), 0, 0),  # an empty name next to the separator: nothing stays
            f'<ul><li>t -- <img src="x"> {DATE}</li></ul>': ('<ul><li>t -- <img src="x"> </li></ul>', (), 0, 0),
            f"<ul><li>t -- Bob <i>{DATE}</i></li><li>u -- Eve <i>{DATE}</i></li></ul>": ("<ul><li>t -- Bob <i></i></li><li>u -- Eve <i></i></li></ul>", (), 2, 0),
            f"<div><p>a -- b</p> Bob {DATE}</div>": ("<div><p>a -- b</p> Bob </div>", (), 0, 0),  # the separator is in another block
            f"<div><p>a -- b</p> Bob <i>{DATE}</i></div>": ("<div><p>a -- b</p> Bob <i></i></div>", (), 0, 0),
            f"<ul><li>Bob <i>{DATE}</i></li></ul>": ("<ul><li>Bob <i></i></li></ul>", (), 0, 0),  # no separator before the date
            f"<ul><li>t --Bob <i>{DATE}</i></li></ul>": ("<ul><li>t --Bob <i></i></li></ul>", (), 0, 0),
            f"<ul><li>t -- Bob <i>x</i></li><li>Eve <i>{DATE}</i></li></ul>": ("<ul><li>t -- Bob <i>x</i></li><li>Eve <i></i></li></ul>", (), 0, 0),
        }
        for html, (kept, links, unsure, names) in cases.items():
            with self.subTest(html):
                got = strip(html)
                self.assertEqual((got.text, got.links, got.names_unsure, got.names_removed, got.cut), (kept, links, unsure, names, None))

    def test_the_separator_is_looked_for_only_since_the_previous_date_of_the_same_parent(self):
        # Plants: owner.texts is not emptied at a date (the later date finds the earlier separator and takes "c Al" as a name).
        got = strip(f"<p>a -- Bob {DATE} c Al {DATE} e</p>")
        self.assertEqual((got.text, got.names_removed, got.names_unsure), ("<p>a --  c Al  e</p>", 1, 0))
        got = strip(f"<p>a -- {'n' * 41} {DATE} c -- Al {DATE}</p>")  # the first is kept and counted; the second has its own separator
        self.assertEqual((got.text, got.names_removed, got.names_unsure), (f"<p>a -- {'n' * 41}  c -- </p>", 1, 1))

    def test_a_page_with_thousands_of_dates_under_one_parent_costs_time_in_proportion_to_its_size(self):
        # Plants: the search looks at the parent's text back to its start for each date, or rebuilds the span from the first
        # separator for each date (the old code: quadratic, 7 s for 5,000 dates); a text chunk is searched by more than the rule needs.
        # Steps are counted (the characters the separator pattern is given, and the calls), not seconds.
        n = 5000
        pages = {  # name: (html, the text kept, names removed, unsure)
            "items": ("<ul>" + "".join(f"<li>t{i} -- Bob{i} {DATE}</li>" for i in range(n)) + "</ul>",
                      "<ul>" + "".join(f"<li>t{i} -- </li>" for i in range(n)) + "</ul>", n, 0),
            "paragraph": ("<p>" + "".join(f"t{i} -- Bob{i} {DATE} " for i in range(n)) + "</p>",
                          "<p>" + "".join(f"t{i} --  " for i in range(n)) + "</p>", n, 0),
            "no separator": ("<p>" + "".join(f"t{i} Bob{i} {DATE} " for i in range(n)) + "</p>",
                             "<p>" + "".join(f"t{i} Bob{i}  " for i in range(n)) + "</p>", 0, 0),
            "span too long": ("<div>t -- <p>x</p>" + "".join(f"Bob{i} {DATE} " for i in range(n)) + "</div>",
                              "<div>t -- <p>x</p>" + "".join(f"Bob{i}  " for i in range(n)) + "</div>", 0, 1),
            "wrapped dates": ("<p>" + "".join(f"t{i} -- Bob{i} <i>{DATE}</i> " for i in range(n)) + "</p>",
                              "<p>" + "".join(f"t{i} -- Bob{i} <i></i> " for i in range(n)) + "</p>", 0, n),
        }

        class Counting:
            calls = chars = 0

            def finditer(self, text):
                Counting.calls += 1
                Counting.chars += len(text)
                return crawl_pattern.finditer(text)

            def search(self, text):
                Counting.calls += 1
                Counting.chars += len(text)
                return crawl_pattern.search(text)

        crawl_pattern = crawl.NAME_SEPARATOR
        for name, (html, kept, names, unsure) in pages.items():
            Counting.calls = Counting.chars = 0
            with self.subTest(name), mock.patch.object(crawl, "NAME_SEPARATOR", Counting()):
                got = strip(html)
            self.assertEqual((got.text, got.names_removed, got.names_unsure, got.cut), (kept, names, unsure, None), name)
            self.assertLessEqual(Counting.calls, 3 * n, name)
            self.assertLessEqual(Counting.chars, 2 * len(html), name)

    def test_a_name_of_40_characters_is_cut_and_one_of_41_is_kept_whatever_the_bytes(self):
        # Plants: the bound is measured in bytes (len(name.encode())) or in UTF-16 units; it is measured on the span with its tags.
        for label, ch in (("three-byte", "\u3042"), ("outside the BMP", "\U00020000"), ("two-byte", "\u00e9"), ("hangul", "\uac00")):
            for name, count, tail in ((f"{ch * 40}", 1, ""), (f"{ch * 41}", 0, f"{ch * 41} "),
                                      (f"<b>{ch * 20}</b> <i>{ch * 19}</i>", 1, ""), (f"<b>{ch * 20}</b> <i>{ch * 20}</i>", 0, None)):
                html = f"<ul><li>t -- {name}{DATE}</li></ul>"
                with self.subTest(label, name=name[:12], count=count):
                    got = strip(html)
                    self.assertEqual((got.names_removed, got.names_unsure, got.cut), (count, 1 - count, None))
                    self.assertEqual(got.text, "<ul><li>t -- </li></ul>" if count else f"<ul><li>t -- {name}</li></ul>")

    def test_the_unsure_count_is_recorded_and_status_and_the_get_line_print_it(self):
        # Plants: the record has no counter; status leaves the line out; the get line does not tell.
        self.site.pages[PREFIX + "A"] = Page(f"<html><body><ul><li>a -- Bob {DATE}</li><li>b -- x<p>q</p>{DATE}</li></ul></body></html>")
        code, out, err = self.env.run("get", "A")
        self.assertEqual((code, err), (0, ""))
        self.assertIn("1 names removed, 1 dates removed with the text before them kept (names_unsure), whole", out)
        line = json.loads((self.env.data / "index.jsonl").read_text())
        self.assertEqual((line["names_removed"], line["names_unsure"]), (1, 1))
        status = self.env.run("status")[1]
        self.assertIn("names_unsure: 1 dates removed with the text before them kept, in 1 pages (read those pages by hand): pages/", status)
        self.assertIn("comment names: 1 removed with their dates\n", status)


class RestripCommand(Base):
    """`restrip` strips the saved pages again with the current rules; it asks for nothing."""

    OLD = f'<html><body><ul><li>Rule holds. -- Bob {DATE}</li></ul><div class="sidebar">side</div><p>keep</p></body></html>'

    def saved(self, text: str = OLD, **record) -> dict:
        """A page saved earlier: the text is written as it was, and the index line is as the old tool wrote it (no counter of names)."""
        self.site.pages[PREFIX + "A"] = page(title="A")
        self.assertEqual(self.env.run("get", "A")[0], 0)
        path = self.env.data / "index.jsonl"
        line = json.loads(path.read_text())
        line.pop("names_removed")
        data = text.encode()
        (self.env.data / line["file"]).write_bytes(gzip.compress(data, mtime=0))
        line = {**line, "sha256": hashlib.sha256(data).hexdigest(), **record}
        path.write_text(json.dumps(line) + "\n")
        self.site.requests.clear()
        return line

    def index(self) -> list[dict]:
        return [json.loads(line) for line in (self.env.data / "index.jsonl").read_text().splitlines()]

    def test_a_saved_page_loses_a_name_and_its_index_line_follows_it(self):
        # Plants: the name stays; the index line keeps the old hash; the counters are not added to; the line moves (time) or one is added.
        # The saved text is written by hand with its date still in it: a page saved by the old rules has no date left to find.
        before = self.saved()
        code, out, err = self.env.run("restrip")
        self.assertEqual((code, err), (0, ""))
        self.assertIn("1 of 1 saved pages changed", out)
        new = '<html><body><ul><li>Rule holds. -- </li></ul><div class="sidebar">side</div><p>keep</p></body></html>'
        self.assertEqual(self.env.saved_text(PREFIX + "A"), new)
        (line,) = self.index()
        self.assertEqual(line, {**before, "sha256": hashlib.sha256(new.encode()).hexdigest(), "removed": before["removed"] + 1,
                                "names_removed": 1})
        self.assertEqual(self.site.requests, [])

    def test_a_second_run_changes_nothing(self):
        # Plants: the counters are written again on every run; the file is written when its text is the same.
        self.saved()
        self.assertEqual(self.env.run("restrip")[0], 0)
        files = {p: p.read_bytes() for p in self.env.data.rglob("*") if p.is_file() and p.name != "run.lock"}
        stamps = {p: p.stat().st_mtime_ns for p in files}
        code, out, err = self.env.run("restrip")
        self.assertEqual((code, err), (0, ""))
        self.assertIn("0 of 1 saved pages changed", out)
        self.assertEqual({p: p.read_bytes() for p in files}, files)
        self.assertEqual({p: p.stat().st_mtime_ns for p in files}, stamps)

    def test_it_works_with_a_stop_record_and_the_hosts_lock_held_and_never_asks_or_takes_the_lock(self):
        # Plants: restrip builds a Crawler, takes the host lock or reads the stop record; it looks at the home directory.
        self.saved()
        (self.env.data / "stop.json").write_text('{"time": "t", "reason": "r"}')
        host_lock = crawl.host_lock_path(self.env.base, self.env.hooks())
        with open(host_lock, "a") as held:
            fcntl.flock(held, fcntl.LOCK_EX | fcntl.LOCK_NB)
            with mock.patch.object(Path, "home", side_effect=AssertionError("the home directory")):
                code, out, err = self.env.run("restrip")
        self.assertEqual((code, err, self.site.requests, self.env.other.requests), (0, "", [], []))
        self.assertIn("1 of 1 saved pages changed", out)
        self.assertEqual([p.name for p in self.env.locks.glob("*.lock")], [host_lock.name])

    def test_a_run_that_holds_the_data_directory_keeps_it_out(self):
        # Plant: restrip does not take the lock of the data directory.
        before = self.saved()
        with open(self.env.data / "run.lock", "a") as held:
            fcntl.flock(held, fcntl.LOCK_EX | fcntl.LOCK_NB)
            code, _, err = self.env.run("restrip")
        self.assertEqual(code, 4)
        self.assertIn("another run holds the lock", err)
        self.assertEqual(self.index(), [before])

    def test_a_selector_added_after_the_page_was_saved_takes_effect_and_a_cut_page_stays_cut(self):
        # Plants: a cut page is stored as whole, or kept as saved because of the open elements at its end; strip.json is not read; the
        # counters are replaced and not added to.
        text = '<html><body><div class="sidebar">side</div><div><p>a'  # saved cut: its elements were open at the cut
        before = self.saved(text, to_end=True, cut=[100, "</body> while <div> is open"], removed=5, names_removed=2)
        (self.env.data / "strip.json").write_text('{"selectors": ["div.sidebar"]}')
        code, out, err = self.env.run("restrip")
        self.assertEqual((code, err), (0, ""))
        self.assertEqual(self.env.saved_text(PREFIX + "A"), "<html><body><div><p>a")
        (line,) = self.index()
        self.assertEqual((line["to_end"], line["cut"], line["removed"], line["names_removed"], line["sha256"]),
                         (True, [100, "</body> while <div> is open"], 6, 2,
                          hashlib.sha256(b"<html><body><div><p>a").hexdigest()))

    def test_a_page_the_current_rules_would_cut_stays_as_saved_and_the_run_says_so(self):
        # Plant: the page is stored cut although it was saved whole.
        text = "<html><body><div>a</span></div></body></html>"
        before = self.saved(text)
        code, out, err = self.env.run("restrip")
        self.assertEqual(code, 2)
        self.assertIn("kept as saved", err)
        self.assertEqual((self.env.saved_text(PREFIX + "A"), self.index()), (text, [before]))

    def test_a_saved_page_that_is_not_what_the_index_says_stops_the_command_and_changes_nothing(self):
        # Plant: restrip reads the saved file without Store.read_page (the hash is not checked).
        self.saved()
        (self.env.data / crawl.page_file(self.env.base + PREFIX + "A")).write_bytes(gzip.compress(b"other"))
        before = self.index()
        code, _, err = self.env.run("restrip")
        self.assertEqual(code, 2)
        self.assertIn("is not the page this tool saved", err)
        self.assertEqual(self.index(), before)

    NEW_TEXT = '<html><body><ul><li>Rule holds. -- </li></ul><div class="sidebar">side</div><p>keep</p></body></html>'

    def interrupted_after(self, step: str) -> dict:
        """restrip is interrupted (as a Ctrl-C would) at the start of the Store method `step`, or, for "end", right after finish_new
        has run. The steps are the Store methods the command calls, one after the other."""
        before = self.saved()
        real = crawl.Store.finish_new

        def stop(*args, **kwargs):
            if step == "end":
                real(*args, **kwargs)
            raise KeyboardInterrupt

        with mock.patch.object(crawl.Store, "finish_new" if step == "end" else step, stop), self.assertRaises(KeyboardInterrupt):
            self.env.run("restrip")
        return before

    def page_file_of(self) -> Path:
        return self.env.data / crawl.page_file(self.env.base + PREFIX + "A")

    def assert_readers_are_content(self):
        """text, status and get write no stop record and name no file they do not understand."""
        for argv in (("text", "A"), ("status",), ("get", "A")):
            code, out, err = self.env.run(*argv)
            self.assertIsNone(self.env.stop_record(), argv)
            self.assertNotIn("is not the page this tool saved", err, argv)
            self.assertNotIn("does not list", err + out, argv)
            self.assertIn(code, (0,), (argv, err))

    def assert_settled(self, changed: int):
        code, out, err = self.env.run("restrip")
        self.assertEqual((code, err), (0, ""))
        self.assertIn(f"{changed} of 1 saved pages changed", out)
        self.assertEqual(self.env.saved_text(PREFIX + "A"), self.NEW_TEXT)
        (line,) = self.index()
        self.assertEqual(line["sha256"], hashlib.sha256(self.NEW_TEXT.encode()).hexdigest())
        self.assertEqual(list((self.env.data / "pages").glob("*.new")), [])
        self.assertEqual(self.env.run("restrip")[1:], ("0 of 1 saved pages changed\n", ""))

    def test_interrupted_before_the_new_page_is_written_nothing_changed(self):
        # Plants: the old file is replaced before the index is. (The first step of the three leaves nothing: write_new is the first call.)
        before = self.interrupted_after("write_new")
        self.assertEqual((list((self.env.data / "pages").glob("*.new")), self.index()), ([], [before]))
        self.assert_readers_are_content()
        self.assert_settled(1)

    def test_interrupted_after_the_new_page_is_written_the_old_page_and_the_index_still_agree_and_the_leftover_is_deleted(self):
        # Plants: restrip does not delete a `.new` that the index does not vouch for; check_pages counts `.new` as a file the index
        # does not list (get writes a stop record); the index is written before the new page.
        before = self.saved()
        old_bytes = self.page_file_of().read_bytes()
        with mock.patch.object(crawl.Store, "replace_index", side_effect=KeyboardInterrupt), self.assertRaises(KeyboardInterrupt):
            self.env.run("restrip")
        (leftover,) = (self.env.data / "pages").glob("*.new")
        self.assertEqual((self.page_file_of().read_bytes(), self.index()), (old_bytes, [before]))
        self.assertEqual(gzip.decompress(leftover.read_bytes()).decode(), self.NEW_TEXT)
        self.assert_readers_are_content()
        self.assertTrue(leftover.exists())  # the readers leave it where it is
        self.assertEqual(self.env.saved_text(PREFIX + "A"), self.OLD)
        self.assert_settled(1)

    def test_a_new_page_cut_short_by_the_interruption_is_deleted_too(self):
        # Plant: a `.new` is taken for the page without its hash being compared (the truncated gzip is renamed over the page).
        before = self.saved()
        leftover = self.page_file_of().with_name(self.page_file_of().name + ".new")
        leftover.write_bytes(gzip.compress(self.NEW_TEXT.encode(), mtime=0)[:20])
        self.assert_readers_are_content()
        self.assert_settled(1)

    def test_interrupted_after_the_index_is_written_the_readers_read_the_new_page_and_restrip_renames_it(self):
        # Plants: read_page does not look at `.new` (text and get stop); restrip does not rename a `.new` whose hash the index holds
        # (settle_new is not called) so the file stays the old page; the rename is made before the index line is written.
        before = self.saved()
        with mock.patch.object(crawl.Store, "finish_new", side_effect=KeyboardInterrupt), self.assertRaises(KeyboardInterrupt):
            self.env.run("restrip")
        (leftover,) = (self.env.data / "pages").glob("*.new")
        (line,) = self.index()
        self.assertEqual(line["sha256"], hashlib.sha256(self.NEW_TEXT.encode()).hexdigest())
        self.assertEqual(gzip.decompress(self.page_file_of().read_bytes()).decode(), self.OLD)  # the old file, not yet replaced
        code, out, err = self.env.run("text", "A")
        self.assertEqual((code, err), (0, ""))
        self.assertNotIn("Bob", (self.env.data / "text" / crawl.text_name(self.env.base + PREFIX + "A")).read_text())
        self.assert_readers_are_content()
        self.assertTrue(leftover.exists())
        self.assert_settled(0)

    def test_interrupted_after_the_rename_the_files_and_the_index_agree_already(self):
        # Plant: the rename is not made (finish_new does nothing) and the page stays old with a `.new` beside it.
        self.interrupted_after("end")
        self.assertEqual(list((self.env.data / "pages").glob("*.new")), [])
        self.assertEqual(self.env.saved_text(PREFIX + "A"), self.NEW_TEXT)
        self.assert_readers_are_content()
        self.assert_settled(0)

    def test_a_leftover_new_page_is_deleted_even_when_the_page_needs_no_change(self):
        # Plant: settle_new never deletes (the leftover goes only when a later write replaces it).
        before = self.saved(self.NEW_TEXT)
        leftover = self.page_file_of().with_name(self.page_file_of().name + ".new")
        leftover.write_bytes(gzip.compress(b"other", mtime=0))
        code, out, err = self.env.run("restrip")
        self.assertEqual((code, err), (0, ""))
        self.assertIn("0 of 1 saved pages changed", out)
        self.assertEqual((leftover.exists(), self.env.saved_text(PREFIX + "A"), self.index()), (False, self.NEW_TEXT, [before]))

    def test_the_unsure_count_of_a_restripped_page_is_added_to_the_line(self):
        # Plant: restrip writes 0 or the old count and not the sum.
        self.saved(f"<html><body><ul><li>a -- x<p>q</p>{DATE}</li></ul></body></html>", names_unsure=2)
        self.assertEqual(self.env.run("restrip")[0], 0)
        (line,) = self.index()
        self.assertEqual((line["names_unsure"], line["names_removed"]), (3, 0))
        self.assertEqual(self.env.saved_text(PREFIX + "A"), "<html><body><ul><li>a -- x<p>q</p></li></ul></body></html>")

    def test_a_new_page_the_index_does_not_account_for_is_left_alone_and_get_stops_on_it_as_on_any_stray_file(self):
        # Plant: settle_new deletes or renames a file that no index line names.
        self.saved()
        stray = self.env.data / "pages" / "stray.html.gz.new"
        stray.write_bytes(b"x")
        self.assertEqual(self.env.run("restrip")[0], 0)
        self.assertTrue(stray.exists())
        self.assertEqual(self.env.run("get", "A")[0], 1)
        self.assertIn("does not list", self.env.stop_record()["reason"])


if __name__ == "__main__":
    unittest.main()
