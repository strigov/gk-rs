"""Воспроизводит указатель статей из локальных HTML-снимков. Нужен beautifulsoup4.

python tools/index_part1.py target/cp.html target/kontur.html target/la.html
Проверка ничего не перезаписывает. Для обновления индекса добавьте --write.
Источники снимков и порядок обновления описаны в docs/part1.md.
"""

import argparse
import re
from collections import defaultdict
from pathlib import Path

from bs4 import BeautifulSoup


NUMBER = r"\d+(?:\.\d+(?:-\d+)?)?"
ITEM = rf"{NUMBER}(?: [-–—] {NUMBER})?"
SEPARATOR = r"(?:, | и | или )"
ARTICLE_REFS = re.compile(rf"\bстат(?:ь[а-яё]+|ей) ({ITEM}(?:{SEPARATOR}{ITEM})*)\b", re.I)


def article_refs(text):
    """Номера и диапазоны из абзаца, включая ссылки без полной HTML-разметки."""
    for match in ARTICLE_REFS.finditer(text):
        # Пропускаем ссылки на другие акты, например ст. 40 закона № 73-ФЗ в ст. 240.
        tail = text[match.end():]
        if not re.match(r"(?:$|[.,);:]| (?:настоящего Кодекса|и|или)\b)", tail, re.I):
            continue
        yield from re.split(SEPARATOR, match[1], flags=re.I)


def resolve_refs(article, items, numbers, positions):
    """Раскрываем диапазоны в порядке статей акта, включая дробные номера."""
    refs = {}
    for item in items:
        bounds = re.split(r" [-–—] ", item)
        if len(bounds) == 1:
            if item in positions:
                refs[item] = None
        elif all(n in positions for n in bounds):
            start, end = (positions[n] for n in bounds)
            refs.update(dict.fromkeys(numbers[start:end + 1]))
    refs.pop(article, None)
    return list(refs)


def read(path):
    return BeautifulSoup(path.read_bytes(), "html.parser")


def headings(soup):
    for a in soup.select("a[href]"):
        label = " ".join(a.text.split())
        if label.startswith(("Глава ", "Статья ")):
            yield label, a["href"]
        elif "Утратил силу" in label and "статья " in label:
            yield label, a["href"]


def articles(soup):
    result = {}
    chapter = None
    for label, href in headings(soup):
        match = re.fullmatch(r"Глава ([0-9.]+)\. (.+)", label)
        if match:
            chapter, name = match.groups()
            yield "chapter", (chapter, name)
            continue
        source = re.fullmatch(r"/document/cons_doc_LAW_5142/([a-f0-9]{40})/", href)[1]
        if "Утратил" in label:
            rows = [(n, "Утратила силу") for n in re.findall(r"[Сс]татья (\d+(?:\.\d+)?(?:-\d+)?)", label)]
        else:
            rows = [re.fullmatch(r"Статья ([\d.-]+)\. (.+)", label).groups()]
        for n, title in rows:
            assert n not in result and chapter
            result[n] = True
            yield "article", (n, chapter, title, source)


def structure(soup):
    """Нумерация из самого акта, без сносок и редакционных примечаний."""
    body = soup.select_one("#js-doc-text-content-part")
    for comment in body.select(".dt-r,.dt-rc"):
        comment.decompose()
    points = {}
    article = None
    links = defaultdict(list)
    for node in body.find_all(recursive=False):
        text = " ".join(node.text.split())
        if node.name in ("h2", "h3"):
            m = re.match(r"Статья ([\d.-]+?)\.? ", text)
            article = m[1] if m and "тратил" not in text else None
            if article:
                points[article] = []
        if not article:
            continue
        if "dt-p" not in node.get("class", []):
            continue
        if re.match(r"^\S+ (Пункт|Часть) утратил", text):
            continue
        m = re.match(r"^(\d+(?:\.\d+)?)\. ", text)
        if m:
            points[article].append(m[1])
        # В «пунктом 2 статьи 28» ссылкой иногда размечено только «пунктом 2».
        links[article].extend(article_refs(text))
    numbers = list(points)
    positions = {n: i for i, n in enumerate(numbers)}
    references = {
        n: resolve_refs(n, items, numbers, positions)
        for n, items in links.items()
    }
    return points, references


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ["consultant", "kontur", "legalacts"]:
        parser.add_argument(name, type=Path)
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    toc = read(args.consultant)
    def labels(soup):
        return [s.split(". ", 1)[0] for s, _ in headings(soup) if s.startswith(("Статья ", "Глава "))]
    assert labels(toc) == labels(read(args.legalacts)), "Различаются оглавления"
    points, references = structure(read(args.kontur))
    assert points, "Не найдены статьи"
    files = {"chapters.psv": [], "index.psv": []}
    live, base = set(), set()
    for kind, row in articles(toc):
        if kind == "chapter":
            files["chapters.psv"].append("|".join(row))
            continue
        n, chapter, title, source = row
        if n.isdigit():
            base.add(int(n))
        fields = ""
        if title != "Утратила силу":
            live.add(n)
            fields = ",".join(points[n] or ["0"])
        files["index.psv"].append("|".join([n, chapter, title, fields, source, ",".join(references.get(n, []))]))
    assert live == points.keys()
    assert base == set(range(1, 454))
    for file, rows in files.items():
        path = Path(__file__).resolve().parents[1] / "crates/gk-part-1/rules" / file
        data = "\n".join(rows) + "\n"
        if args.write:
            path.write_text(data, encoding="utf-8", newline="\n")
        elif path.read_text(encoding="utf-8") != data:
            raise SystemExit(f"Обнаружены изменения в {file}")
    print(len(live), len(files["index.psv"]) - len(live), len(files["chapters.psv"]))


if __name__ == "__main__":
    main()
