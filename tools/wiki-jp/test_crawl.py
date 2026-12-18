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
import re
import socket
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
from urllib.parse import urlsplit

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import crawl  # noqa: E402

PREFIX = "/dominiondeck/"
TOP = PREFIX
ROBOTS = "User-agent: *\nDisallow: /*?\nDisallow: /*/::*\nAllow: /common/\nSitemap: {base}/sitemap-index.xml\n"
START = datetime(2026, 12, 19, 2, 0, 0).timestamp()


class FakeClock(crawl.Clock):
    def __init__(self, t: float = START):
        self.t = t
        self.sleeps: list[float] = []
        self.on_sleep = None  # a callable run while the crawler waits

    def time(self):
        return self.t

    def sleep(self, seconds):
        self.sleeps.append(seconds)
        self.t += seconds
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


@dataclass
class Seen:
    t: float
    method: str
    path: str
    headers: dict


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def serve(self):
        site = self.server.site
        site.requests.append(Seen(site.clock.time(), self.command, self.path, dict(self.headers)))
        page = site.pages.get(self.path) or Page("<html><body>missing</body></html>", 404)
        site.clock.t += page.delay
        body = page.body.encode()
        self.send_response(page.status)
        self.send_header("Content-Type", page.ctype)
        self.send_header("Content-Length", str(len(body)))
        for key, value in page.headers.items():
            self.send_header(key, value)
        self.end_headers()
        self.wfile.write(body)
        site.served[self.path] = len(body)

    do_GET = do_POST = do_HEAD = do_PUT = serve


class Site:
    def __init__(self, clock):
        self.clock, self.requests, self.pages, self.served = clock, [], {}, {}
        self.server = HTTPServer(("127.0.0.1", 0), Handler)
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
        self.base = self.site.base
        self.site.pages = default_pages(self.site, self.other)

    def run(self, cmd: str, *extra: str) -> tuple[int, str, str]:
        argv = [cmd, "--base-url", self.base, "--data-dir", str(self.data), *extra]
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = crawl.main(argv, hooks=crawl.Hooks(self.clock))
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
    return [b.t - a.t for a, b in zip(site.requests, site.requests[1:])]


def no_real_sleep(seconds):
    raise AssertionError(f"a real sleep of {seconds} s in a test")


_real_create_connection, _real_getaddrinfo = socket.create_connection, socket.getaddrinfo


def loopback_only(address, *args, **kwargs):
    if address[0] != "127.0.0.1":
        raise AssertionError(f"a connection to {address[0]} in a test")
    return _real_create_connection(address, *args, **kwargs)


def loopback_lookup_only(host, *args, **kwargs):
    if host != "127.0.0.1":
        raise AssertionError(f"a name lookup of {host} in a test")
    return _real_getaddrinfo(host, *args, **kwargs)


class Base(unittest.TestCase):
    """Every test runs with the real sleep, every connection off the loopback and every name lookup
    made to raise."""

    def setUp(self):
        for patcher in (mock.patch.object(time, "sleep", no_real_sleep),
                        mock.patch.object(socket, "create_connection", loopback_only),
                        mock.patch.object(socket, "getaddrinfo", loopback_lookup_only)):
            patcher.start()
            self.addCleanup(patcher.stop)
        self.env = Env(self)
        self.site = self.env.site

    def crawler(self, *extra: str) -> crawl.Crawler:
        hooks = crawl.Hooks(self.env.clock)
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
        self.site.pages["/robots.txt"].body += "Crawl-delay: 30\n"
        self.env.fetch()
        self.assertGreater(len(self.site.requests), 3)
        self.assertTrue(all(g >= 30 for g in gaps(self.site)), gaps(self.site))


    def test_r01_a_crawl_delay_holds_across_runs(self):
        self.site.pages["/robots.txt"].body += "Crawl-delay: 30\n"
        self.env.fetch("--max-pages", "1")
        self.env.fetch("--max-pages", "1")
        self.assertEqual(len(self.site.requests), 4)
        self.assertTrue(all(g >= 30 for g in gaps(self.site)), gaps(self.site))
        self.assertIn("crawl-delay\t30", (self.env.data / "events.log").read_text())

    def test_r01_a_crawl_delay_over_what_the_tool_waits_stops_and_is_not_shortened(self):
        self.site.pages["/robots.txt"].body += "Crawl-delay: 700\n"
        code, _, err = self.env.fetch()
        self.assertEqual((code, self.site.paths(), self.env.clock.sleeps), (1, ["/robots.txt"], [11]))
        self.assertIn("does not shorten", err)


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
        self.site.pages[PREFIX + "A"] = Page("", 301, headers={"Location": PREFIX + "D"})
        self.assertEqual(self.env.fetch()[0], 0)
        self.assertEqual(self.site.paths().count(PREFIX + "D"), 1)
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
        self.assertTrue(all(g >= 11 for g in gaps(self.site)), gaps(self.site))

    def test_r03_robots_is_paced_too(self):
        self.env.fetch("--interval", "20")
        self.assertGreaterEqual(self.site.requests[1].t - self.site.requests[0].t, 21)

    def test_r03_an_interval_below_the_floor_is_refused(self):
        for bad in ("4", "4.99", "0", "-10", "nan", "inf", "-inf", "601", "1e400"):
            with self.subTest(bad):
                for cmd in ("fetch", "probe"):
                    code, _, err = self.env.run(cmd, "--interval=" + bad)
                    self.assertEqual((code, self.site.requests), (2, []))
                    self.assertIn("at least 5", err)

    def test_r03_the_limits_of_the_other_numbers_are_refused_before_a_request(self):
        for option, bad in (("--max-pages", "0"), ("--max-pages", "-1"), ("--max-pages", "1001"),
                            ("--window", "25:00-26:00"), ("--window", "02:60-03:00"), ("--window", "02:00-02:00"),
                            ("--window", "２:００-３:００"), ("--window", "2:00-3:00")):
            with self.subTest(option + " " + bad):
                self.assertEqual(self.env.run("fetch", f"{option}={bad}")[0], 2)
                self.assertEqual(self.site.requests, [])
        self.assertEqual(self.env.run("status", "--sample=-1")[0], 2)
        self.assertEqual(self.env.run("fetch", "--window", "any", "--interval", "600", "--max-pages", "1")[0], 0, "the limits themselves are allowed")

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

    def test_r03_the_clock_moving_back_never_stretches_the_wait(self):
        crawler = self.crawler()
        crawler.load_robots()
        self.env.clock.t -= 7200
        with self.assertRaisesRegex(crawl.Stop, "more than this tool waits"):
            crawler.get(self.env.base + TOP, "page")
        self.assertEqual(self.site.paths(), ["/robots.txt"])

    def test_rA_every_run_waits_the_full_interval_before_its_first_request(self):
        # Plant: next_at = 0.0 in Crawler.__init__.
        self.assertEqual(self.env.fetch("--max-pages", "1")[0], 0)
        self.assertGreaterEqual(self.site.requests[0].t - START, 11, "the first run waits too")
        ended = self.env.clock.t
        with open(self.env.data / "requests.log", "a") as log:  # the previous run's times are not read
            log.write(f"{datetime.fromtimestamp(START).astimezone().isoformat()}\tGET\tx\t200\t-100000000\t0\n")
        self.assertEqual(self.env.fetch("--max-pages", "1")[0], 0)
        self.assertGreaterEqual(self.site.requests[2].t - ended, 11)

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


class Rule05Budget(Base):
    def test_r05_max_pages(self):
        self.assertEqual(self.env.fetch("--max-pages", "2")[0], 0)
        self.assertEqual(len([p for p in self.site.paths() if p != "/robots.txt"]), 2)

    def test_r05_outside_the_window_nothing_is_requested(self):
        code, out, _ = self.env.run("fetch", "--window", "08:00-09:00")
        self.assertEqual((code, self.site.requests), (0, []))
        self.assertIn("no request made", out)

    def test_r05_wait_for_window_sleeps_until_it_opens(self):
        self.assertEqual(self.env.run("fetch", "--window", "03:00-04:00", "--wait-for-window")[0], 0)
        self.assertGreaterEqual(self.site.requests[0].t - START, 3600)
        self.assertGreaterEqual(datetime.fromtimestamp(self.site.requests[0].t).hour, 3)

    def test_r05_it_stops_when_the_window_closes(self):
        code, out, _ = self.env.run("fetch", "--window", "02:00-02:01", "--interval", "20")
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
        self.assertEqual({"url", "status", "time", "bytes", "sha256", "file", "removed", "to_end"}, set(rows[0]))
        self.assertEqual([r["url"] for r in rows][:2], [self.env.base + TOP, self.env.base + PREFIX + "A"])

    def test_r06_one_run_at_a_time(self):
        self.env.data.mkdir(parents=True)
        with open(self.env.data / "run.lock", "a") as held:
            fcntl.flock(held, fcntl.LOCK_EX | fcntl.LOCK_NB)
            code, _, err = self.env.fetch()
        self.assertEqual((code, self.site.requests), (4, []))
        self.assertIn("lock", err)


class StopRecordAfterTheLock(Base):
    def write_record(self):
        self.env.data.mkdir(parents=True, exist_ok=True)
        (self.env.data / "stop.json").write_text(json.dumps({"time": "t", "reason": "written by another run"}))

    def test_the_stop_record_is_read_after_the_lock_is_taken(self):
        original = crawl.Store.lock

        def lock_after_a_record(store):
            self.write_record()  # the other run writes its record and lets go, just before this run locks
            return original(store)

        with mock.patch.object(crawl.Store, "lock", lock_after_a_record):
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
        self.assertEqual((env.run("fetch")[0], env.site.requests), (3, []), "a link to nothing is a record too")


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
        for name in ("コメント/Bob", "Comments/Bob", ":Config", "pic.PNG", "a.css"):
            self.assertTrue(crawl.excluded(crawl.canonical(PREFIX + name, origin + TOP)), name)
        self.assertFalse(crawl.excluded(crawl.canonical(PREFIX + "Smithy", origin + TOP)))


class Rule08WhatIsSaved(Base):
    def test_r08_forms_and_comment_elements_are_removed_before_saving(self):
        self.env.fetch()
        text = self.env.saved_text(TOP)
        self.assertIn("keep this text", text)
        for gone in ("<form", "Comment-box", "user-comment", "SecretFromComment", "msg"):
            self.assertNotIn(gone, text)
        self.assertIn("pcmt_area", text, "only forms and elements named comment are removed by default")

    def test_rB_the_stripper_removes_too_much_never_too_little(self):
        # Plants: end the removal at any end tag of a kept element; drop set_cdata_mode for RAW_TEXT; drop the plaintext branch.
        cases = [  # (html, kept, removed, ran to the end, text a browser shows inside the removed element)
            # the div is special, so </span> inside it is ignored ("any other end tag" in body)
            ('<span><div class="comment">x</span>SECRET</div>kept', '<span>kept', 1, False, "SECRET"),
            # the adoption agency moves SECRET into the div, the furthest block of the open b
            ('<b><div class="comment">x</b>SECRET</div>kept', '<b>kept', 1, False, "SECRET"),
            # <div> closes the p first; the stray </p> makes an empty p inside the div, then SECRET follows
            ('<p><div class="comment">x</p>SECRET</div>', '<p>', 1, False, "SECRET"),
            # a nested div of the same name needs its own end tag
            ('<p>a</p><div class="comment"><div>x</div>LEAK</div><p>b</p>', '<p>a</p><p>b</p>', 1, False, "LEAK"),
            # a non-void element written with /> is an open tag; its end tag never comes
            ('<p>a</p><div class="comment"/>SECRET<p>b</p>', '<p>a</p>', 1, True, "SECRET"),
            # an unclosed form takes the cells after it; this tool takes the rest of the document
            ('<table><tr><td>k<form/>SECRET2</td><td>keep2</td></tr></table>', '<table><tr><td>k', 1, True, "SECRET2"),
            # a comment hides its </div>
            ('<div class="comment"><!-- </div> -->LEAK</div>k', 'k', 1, False, "LEAK"),
            # a void element is only itself
            ('<p>a<br>b</p><input class="comment"><p>c<img src="i.png"/></p>', '<p>a<br>b</p><p>c<img src="i.png"/></p>', 1, False, None),
            # after <plaintext> the rest of the document is text, so the comment element is never closed
            ('<p>a</p><div class="comment"><plaintext></div>SECRET</plaintext></div>k', '<p>a</p>', 1, True, "SECRET"),
            # a kept <plaintext> turns the rest into text, which this tool removes
            ('<p>a</p><plaintext><div class="comment">x</div>k', '<p>a</p>', 0, True, None),
            # a browser ends the textarea at </textarea x>; a parser that reads past it makes this tool remove the rest
            ('<textarea>a</textarea x><div class="comment">SECRET</div>k</textarea>', None, None, None, "SECRET"),
        ]
        for tag in sorted(crawl.RAW_TEXT):
            # the content of a raw text or escapable raw text element is text, so its </div> is not a tag
            cases.append((f'<div class="comment"><{tag}></div>SECRET</{tag}>s2</div>kept', 'kept', 1, False, "SECRET"))
        for html, kept, removed, to_end, inside in cases:
            with self.subTest(html):
                got = crawl.strip_html(html, [])
                if kept is not None:
                    self.assertEqual(got, crawl.Stripped(kept, removed, to_end))
                if inside:
                    self.assertNotIn(inside, got.text)

    def test_rB_the_index_and_status_count_what_the_stripper_removed(self):
        # Plant: Crawler.record writes removed 0 and to_end False.
        self.site.pages[PREFIX + "A"] = page(extra='<div class="comment">never closed')
        self.env.fetch()
        rows = {r["url"]: r for r in map(json.loads, (self.env.data / "index.jsonl").read_text().splitlines())}
        self.assertEqual((rows[self.env.base + TOP]["removed"], rows[self.env.base + TOP]["to_end"]), (3, False))
        self.assertEqual((rows[self.env.base + PREFIX + "A"]["removed"], rows[self.env.base + PREFIX + "A"]["to_end"]), (1, True))
        self.assertIn("stripper: 4 elements removed; on 1 of 5 pages removal ran to the end", self.env.run("status")[1])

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
            args = crawl.build_parser().parse_args(["status", "--base-url", self.env.base, "--data-dir", str(path)])
            return crawl.make_config(args, None)

        self.assertEqual(config(crawl.SOURCES / "wiki-jp-crawl").data_dir, (crawl.SOURCES.resolve() / "wiki-jp-crawl"))
        for outside in (crawl.SOURCES, crawl.SOURCES / ".." / "x", self.env.data, Path("/tmp/x")):
            with self.assertRaises(crawl.ConfigError, msg=str(outside)):
                config(outside)
        err = io.StringIO()
        with contextlib.redirect_stderr(err):
            code = crawl.main(["fetch", "--base-url", self.env.base, "--data-dir", str(self.env.data)])
        self.assertEqual((code, self.site.requests), (2, []))


class Rule09Identity(Base):
    def test_r09_user_agent_names_the_interval_and_no_browser(self):
        self.env.fetch()
        agents = {r.headers["User-Agent"] for r in self.site.requests}
        self.assertEqual(agents, {"polite-research-crawler/0.1 (personal non-commercial research; one request per 10 s; obeys robots.txt)"})
        env = Env(self)
        env.fetch("--interval", "12", "--contact", "a note from the human")
        (agent,) = {r.headers["User-Agent"] for r in env.site.requests}
        self.assertIn("one request per 12 s", agent)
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


class Commands(Base):
    def test_probe_makes_three_requests_saves_nothing_and_prints_names_only(self):
        code, out, _ = self.env.run("probe")
        self.assertEqual((code, self.site.paths()), (0, ["/robots.txt", "/sitemap-index.xml", TOP]))
        self.assertIn("3 entries, 2 mention dominiondeck", out)
        self.assertIn('class="Comment-box"', out)
        self.assertIn('id="pcmt_area"', out)
        self.assertIn("in-wiki links", out)
        self.assertNotIn("keep this text", out)
        self.assertEqual(sorted(p.name for p in self.env.data.iterdir()), ["events.log", "requests.log", "run.lock"])

    def test_status_reads_only_local_files(self):
        self.env.fetch()
        before = len(self.site.requests)
        code, out, _ = self.env.run("status", "--sample", "2")
        self.assertEqual((code, len(self.site.requests)), (0, before))
        self.assertIn("saved 5", out)
        self.assertIn("frontier: 3 (robots", out)
        self.assertIn("stop record: none", out)
        self.assertIn("stripper: 3 elements removed; on 0 of 5 pages", out)
        self.assertEqual(out.count("pages/"), 2)

    def test_the_test_guards_are_in_place(self):
        self.assertIs(time.sleep, no_real_sleep)
        self.assertIs(socket.create_connection, loopback_only)
        self.assertIs(socket.getaddrinfo, loopback_lookup_only)
        with self.assertRaises(AssertionError):
            crawl.Clock().sleep(1)
        with self.assertRaises(AssertionError):
            loopback_only(("203.0.113.1", 80))
        with self.assertRaises(AssertionError):
            socket.getaddrinfo("203.0.113.1", 80)

    def test_the_tests_start_no_process_and_every_test_class_is_guarded(self):
        # Plants: import subprocess here; define a class on unittest.TestCase.
        tree = ast.parse(Path(__file__).read_text())
        imported = {a.name.split(".")[0] for n in ast.walk(tree) if isinstance(n, ast.Import) for a in n.names}
        imported |= {n.module.split(".")[0] for n in ast.walk(tree) if isinstance(n, ast.ImportFrom) and n.module}
        self.assertLessEqual(imported, {"__future__", "ast", "contextlib", "crawl", "dataclasses", "datetime", "fcntl", "gzip",
                                        "hashlib", "http", "io", "json", "pathlib", "re", "socket", "sys", "tempfile",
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
                              hooks=crawl.Hooks(self.env.clock))
        self.assertEqual(code, 1)
        self.assertIn("test mode refuses", err.getvalue())
        self.assertEqual(self.env.clock.sleeps, [])

    def test_a_host_name_is_refused_even_when_it_points_at_this_machine(self):
        port = self.site.base.rsplit(":", 1)[1]
        argv = ["probe", "--base-url", f"http://localhost:{port}", "--data-dir", str(self.env.data)]
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            code = crawl.main(argv, hooks=crawl.Hooks(self.env.clock))
        self.assertEqual((code, self.site.requests), (1, []))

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


if __name__ == "__main__":
    unittest.main()
