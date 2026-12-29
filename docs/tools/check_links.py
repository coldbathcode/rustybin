#!/usr/bin/env python3
"""Check local links, fragments and assets in the built mdBook (no dependencies).

Run after `mdbook build docs`. External links are deliberately not requested.
What a page loads by itself (scripts, styles, icons, pictures, frames, and the
fonts and pictures of a stylesheet) must come from the book: an address on
another site is a problem. The analytics beacon of `add_analytics.py` is added
after this check, only where the repository asks for it.
"""
from html.parser import HTMLParser
from pathlib import Path
import re
import sys
from urllib.parse import unquote, urlsplit

# Attributes a browser fetches without a click. A <link> counts by its `rel`.
LOADED = {
    "audio": ("src",),
    "embed": ("src",),
    "iframe": ("src",),
    "img": ("src", "srcset"),
    "input": ("src",),
    "object": ("data",),
    "script": ("src",),
    "source": ("src", "srcset"),
    "video": ("src", "poster"),
}
LOADED_RELS = {"stylesheet", "icon", "preload", "modulepreload", "prefetch", "preconnect", "dns-prefetch", "manifest"}
CSS_ADDRESS = re.compile(
    r"""url\(\s*(?:"([^"]*)"|'([^']*)'|([^)\s]*))\s*\)|@import\s+(?:"([^"]*)"|'([^']*)')""", re.IGNORECASE
)


def outside(address):
    """Whether an address is on another site (`data:` is in the page itself)."""
    url = urlsplit(address.strip())
    return bool(url.netloc) or url.scheme in ("http", "https")


def css_addresses(css):
    css = re.sub(r"/\*.*?\*/", "", css, flags=re.DOTALL)
    return [next(filter(None, found), "") for found in CSS_ADDRESS.findall(css)]


class Page(HTMLParser):
    def __init__(self, source):
        super().__init__(convert_charrefs=True)
        self.ids = set()
        self.links = []
        self.loads = []
        self.in_style = False
        self.feed(source)

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        if attrs.get("id"):
            self.ids.add(attrs["id"])
        for attr in ("href", "src"):
            value = attrs.get(attr)
            if value:
                self.links.append(value)
        for attr in LOADED.get(tag, ()):
            value = attrs.get(attr) or ""
            self.loads += [part.split()[0] for part in value.split(",") if part.strip()] if attr == "srcset" else [value]
        if tag == "link" and LOADED_RELS & set((attrs.get("rel") or "").lower().split()):
            self.loads.append(attrs.get("href") or "")
        self.loads += css_addresses(attrs.get("style") or "")
        self.in_style = tag == "style"

    def handle_endtag(self, tag):
        self.in_style = False

    def handle_data(self, data):
        if self.in_style:
            self.loads += css_addresses(data)


def check(book):
    book = book.resolve()
    pages = {p: Page(p.read_text()) for p in sorted(book.rglob("*.html"))}
    problems = set()
    count = 0
    for source, page in pages.items():
        for address in filter(outside, page.loads):
            problems.add(f"{source.relative_to(book)}: loads from another site: {address}")
        for link in page.links:
            url = urlsplit(link)
            if url.scheme or url.netloc:
                continue
            count += 1
            target = (
                book / unquote(url.path).lstrip("/")
                if url.path.startswith("/")
                else source.parent / unquote(url.path) if url.path else source
            ).resolve()
            if target.is_dir():
                target /= "index.html"
            if not target.is_file():
                problems.add(f"{source.relative_to(book)}: missing target {link}")
            elif url.fragment and target in pages:
                if unquote(url.fragment) not in pages[target].ids:
                    problems.add(f"{source.relative_to(book)}: missing fragment {link}")
    for sheet in sorted(book.rglob("*.css")):
        for address in css_addresses(sheet.read_text()):
            url = urlsplit(address)
            if outside(address):
                problems.add(f"{sheet.relative_to(book)}: loads from another site: {address}")
            elif not url.scheme and url.path:
                count += 1
                if not (sheet.parent / unquote(url.path)).is_file():
                    problems.add(f"{sheet.relative_to(book)}: missing target {address}")
    for problem in sorted(problems):
        print(problem)
    print(f"{len(pages)} pages, {count} local links and assets, {len(problems)} problems")
    return bool(problems)


if __name__ == "__main__":
    book = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else Path(__file__).resolve().parents[1] / "book"
    if not (book / "index.html").is_file():
        sys.exit("Build the documentation first: mdbook build docs")
    sys.exit(check(book))
