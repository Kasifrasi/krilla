"""Reproduce the two-edition Rich Text comparison on Windows with Acrobat Pro."""
import argparse
import csv
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET

from PIL import Image, ImageOps
from pypdf import PdfReader, PdfWriter

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "editions"))
import suite

STAGES = ("krilla", "reference", "untouched", "control", "saved", "edited")
PAIRED = {"plain", "blue", "large", "right", "underline", "strike", "spaces"}
EXTRA = {"double", "word", "doubleWord", "combined"}
MARKERS = """disc circle square none decimal decimal-leading-zero lower-latin upper-latin
lower-greek upper-greek lower-roman upper-roman arabic-indic persian khmer lao thai
cambodian urdu lower-alpha upper-alpha hangul hangul-consonant hiragana hiragana-iroha
katakana katakana-iroha hebrew japanese-formal japanese-informal simp-chinese-formal
simp-chinese-informal trad-chinese-formal trad-chinese-informal""".split()
STYLES = {
    "plain": "", "spaces": "", "blue": "color:#0000ff", "large": "font-size:20pt",
    "right": "text-align:right", "underline": "text-decoration:underline",
    "strike": "text-decoration:line-through", "indent": "text-indent:12pt",
    "margins": "margin-left:10pt;margin-top:3pt;margin-right:4pt;margin-bottom:5pt",
    "lines": "line-height:24pt", "justify": "text-align:justify-all",
    "tracking": "letter-spacing:3pt", "relative": "letter-spacing:0.25em",
    "horizontal": "xfa-font-horizontal-scale:150%;xfa-font-vertical-scale:100%",
    "vertical": "xfa-font-vertical-scale:150%;xfa-font-horizontal-scale:100%",
    "pair": "kerning-mode:pair", "unpaired": "kerning-mode:none",
    "double": "text-decoration:double", "word": "text-decoration:word",
    "doubleWord": "text-decoration:double word",
    "combined": "text-decoration:double word line-through",
}


def require(ok, context):
    if not ok:
        raise ValueError(context)


def clean(text):
    return str(text).replace("\r\n", "\n").replace("\r", "\n").replace("\xa0", " ")


def styles(root):
    result = {}
    for node in root.iter():
        for item in node.get("style", "").split(";"):
            if ":" in item:
                key, value = item.lower().split(":", 1)
                value = value.strip().replace("20.0pt", "20pt")
                result[key.strip()] = sorted(value.split())
    return result


def matches(name, xml):
    root = ET.fromstring(xml)
    css = styles(root)
    if name.startswith("list-"):
        items = root.findall("{*}ol/{*}li")
        return (css.get("list-style-type") == [name[5:]] and len(items) == 2
                and [item.text.lstrip("!") for item in items] == ["AV", "WA"])
    if name == "nested":
        parent = root.find("{*}ol")
        return (parent is not None and parent.get("start") == "4"
                and parent.find("{*}li/{*}ol/{*}li") is not None
                and css.get("xfa-list-item-tags") == ["compound"]
                and css.get("list-style-type") == ["lower-latin"])
    if name == "spaces":
        return "AV   WA" in clean("".join(root.itertext()))
    if name == "lines" and root.find(".//{*}br") is None:
        return False
    expected = styles(ET.Element("span", style=STYLES[name]))
    return all(css.get(key) == value for key, value in expected.items())


def fields(folder, stem):
    path = folder / (stem + ".pdf")
    doc = PdfReader(path)
    require(doc.pdf_header == "%PDF-" + folder.name, path)
    result = {}
    for number, page in enumerate(doc.pages):
        for ref in page.get("/Annots", []):
            widget = ref.get_object()
            field = widget.get("/Parent", ref).get_object()
            name = field["/T"]
            require(name not in result and field["/FT"] == "/Tx"
                    and field["/Ff"] & (1 << 25) and field["/Ff"] & (1 << 12), (path, name))
            normal = widget["/AP"]["/N"].get_data()
            require(normal and field["/DS"] and field["/DA"], (path, name))
            xml = str(field["/RV"])
            result[name] = dict(page=number, rect=list(map(float, widget["/Rect"])),
                                V=clean(field["/V"]), RV=xml, DA=field["/DA"], DS=field["/DS"],
                                AP=hashlib.sha256(normal).hexdigest(),
                                feature=matches(name, xml))
    return result


def probes(folder, stage, expected):
    rows = json.loads((folder / (stage + ".json")).read_text(encoding="utf-16"))
    data = {row["name"]: row for row in rows}
    require(len(rows) == len(data) and data.keys() == expected, (stage, "probe inventory"))
    for name, row in data.items():
        require("error" not in row, (stage, name, row))
    return data


def render(folder, stem, records):
    # Rasterize the stored appearances, without asking Acrobat to synthesize new ones.
    raster = subprocess.run(["pdftoppm", "-r", "144", "-png", stem + ".pdf", stem],
                   cwd=folder, check=True, timeout=120, stderr=subprocess.PIPE)
    (folder / (stem + "-render.log")).write_bytes(raster.stderr)
    if raster.stderr:
        print(folder.name, stem, "review renderer diagnostics", flush=True)
        for line in raster.stderr.splitlines():
            require(b"display font" in line or b"find a font" in line, (stem, line))
    images = {}
    for name, record in records.items():
        page = record["page"] + 1
        if page not in images:
            with Image.open(folder / f"{stem}-{page}.png") as image:
                images[page] = image.convert("RGB")
        image = images[page]
        x, y, u, v = [round(2 * n) for n in record["rect"]]
        crop = image.crop((x, image.height - v, u, image.height - y))
        bounds = ImageOps.invert(crop).getbbox()
        require(bounds, (stem, name, "empty rendering"))
        record["ink"] = bounds
        record["pixels"] = hashlib.sha256(crop.tobytes()).hexdigest()
    base = records["plain"]
    for name, record in records.items():
        record["differs_from_plain"] = record["pixels"] != base["pixels"]
        if name in (PAIRED | EXTRA) - {"plain"}:
            require(record["differs_from_plain"], (stem, name, "no visible effect"))

    def width(name):
        x, _, right, _ = records[name]["ink"]
        return right - x

    def height(name):
        _, y, _, bottom = records[name]["ink"]
        return bottom - y

    require(width("large") > width("plain") and width("spaces") > width("plain")
            and records["right"]["ink"][0] > base["ink"][2], (stem, "size, spaces or alignment"))
    if "double" in records:
        require(height("double") > height("underline")
                and records["word"]["pixels"] != records["underline"]["pixels"]
                and records["doubleWord"]["pixels"] != records["double"]["pixels"],
                (stem, "underline variants"))
    if stem == "krilla":
        require(records["indent"]["ink"][0] - base["ink"][0] == 24
                and records["margins"]["ink"][0] - base["ink"][0] == 20
                and width("justify") > 2 * width("plain") and height("lines") > 2 * height("plain"),
                "paragraph layout")
        if "pair" in records:
            require(width("pair") < width("unpaired") and width("horizontal") > width("plain")
                    and height("vertical") > height("plain")
                    and width("relative") == width("tracking") == width("plain") + 24,
                    "kerning, scaling or tracking")


def compare(folder):
    extended = folder.name == "2.0"
    paired = PAIRED | EXTRA if extended else PAIRED
    expected = (set(STYLES) | {"nested"} | {"list-" + m for m in MARKERS}
                if extended else PAIRED | {"indent", "margins", "justify", "lines"})
    data = {stage: fields(folder, stage) for stage in STAGES}
    for stage, records in data.items():
        require(records.keys() == (paired if stage == "reference" else expected), stage)
        render(folder, stage, records)
    adobe = probes(folder, "reference", paired)
    read = probes(folder, "saved", expected)
    edit = probes(folder, "edited", expected)
    rows = []
    for name, source in data["krilla"].items():
        require(source["feature"], (name, "missing writer property"))
        for stage in ("untouched", "control", "saved", "edited", "reference"):
            if stage == "reference" and name not in paired:
                continue
            actual = data[stage][name]
            for key in ("page", "rect"):
                require(source[key] == actual[key], (stage, name, key))
            require(actual["V"] == ("!" if stage == "edited" else "") + source["V"],
                    (stage, name, "V"))
            if stage == "reference":
                require(actual["feature"] and adobe[name] == read[name], (stage, name, adobe[name], read[name]))
                continue
            for key in ("DA", "DS"):
                require(actual[key] == source[key], (stage, name, key))
            if stage in ("untouched", "control"):
                require(source == actual, (stage, name, "save changed field"))
            if stage == "edited":
                require(actual["AP"] != source["AP"] and actual["pixels"] != source["pixels"],
                        (stage, name, "stale appearance"))
        require(clean(read[name]["text"]) == source["V"] and
                clean(edit[name]["after"]) == "!" + source["V"], (name, "JS text"))
        saved, edited = data["saved"][name], data["edited"][name]
        rows.append(dict(edition=folder.name, field=name,
                         independent="match" if name in paired else "not tested",
                         save_only="unchanged", read_RV="same" if source["RV"] == saved["RV"] else "rewritten",
                         read_feature=saved["feature"], read_pixels_same=saved["pixels"] == source["pixels"],
                         edited_feature=edited["feature"], edited_AP="changed",
                         edited_differs_from_plain=edited["differs_from_plain"]))
    (folder / "objects.json").write_text(json.dumps(data, indent=2), encoding="utf-8")
    return rows


def external(folder, jar, vera):
    docs = {}
    for stem in STAGES:
        path = folder / (stem + ".pdf")
        docs[path] = suite.audit.inspect_pdf(path)
    suite.pdfbox(jar, folder, {p: (d, "-", "krilla" if p.stem == "krilla" else "adobe")
                               for p, d in docs.items()})
    suite.features(vera, folder, "features", docs)


def report(out, rows):
    html = ["""<!doctype html><meta charset="utf-8"><title>Acrobat Rich Text</title>
    <style>body{font:16px system-ui;margin:2em;color:#173044}
    td,th{padding:.45em;text-align:left;border-bottom:1px solid #ccd9df}
    th{position:sticky;top:0;background:#e4edf0}table{border-collapse:collapse}
    .lost{color:#953608;background:#fff2df}a{color:#00665d}</style>
    <h1>Acrobat Pro · Rich Text</h1>
    <p>ISO 32000-1 §12.7.4.3 · ISO 32000-2 §12.7.5.3 · XFA 3.3 ch. 27</p>
    <p>Save-only and script controls preserved all fields. Read and edit use Acrobat's
    richValue API. The edit prefixes <b>!</b>. Retention means the tested property or
    structure remains in /RV. Rendering uses Poppler at 144 dpi.</p>
    <p><a href="results.tsv">Results TSV</a> · See renderer logs for font substitutions.
    Independent pairs compare semantics and layout effects across different fonts.</p>"""]
    for edition in ("1.7", "2.0"):
        folder = out / edition
        selected = [r for r in rows if r["edition"] == edition]
        html.append(f"<h2>PDF {edition} · {len(selected)} fields</h2>")
        links = [s + ".pdf" for s in STAGES] + ["objects.json", "acrobat.log", "pdfbox.log", "features.xml"]
        links.extend(p.name for p in sorted(folder.glob("*-render.log")) if p.stat().st_size)
        html.append(" · ".join(f'<a href="{edition}/{name}">{name}</a>' for name in links))
        html.append("<table><tr><th>Field<th>Independent pair<th>Read + save /RV"
                    "<th>Read pixels<th>Edited /RV<th>Page images</tr>")
        data = json.loads((folder / "objects.json").read_text(encoding="utf-8"))
        for row in selected:
            name = row["field"]
            page = data["krilla"][name]["page"] + 1
            images = " · ".join(f'<a href="{edition}/{s}-{page}.png">{s}</a>'
                                for s in ("krilla", "reference", "saved", "edited") if name in data[s])
            html.append(f"<tr><td>{name}<td>{row['independent']}")
            for key, yes, no in [("read_feature", "retained", "lost"),
                                 ("read_pixels_same", "same", "changed"),
                                 ("edited_feature", "retained", "lost")]:
                html.append(f"<td>{yes}" if row[key] else f'<td class="lost">{no}')
            html.append(f"<td>{images}</tr>")
        html.append("</table>")
    (out / "index.html").write_text("\n".join(html), encoding="utf-8")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--jar", type=Path, default=suite.ROOT / "target/acrobat/pdfbox.jar")
    parser.add_argument("--vera", type=Path, default=suite.ROOT / "target/acrobat/vera/verapdf.bat")
    args = parser.parse_args()
    target = suite.ROOT / "target"
    target.mkdir(exist_ok=True)
    out = Path(tempfile.mkdtemp(prefix="rich-text-", dir=target))
    print(out, flush=True)
    fonts = Path(os.environ["WINDIR"]) / "Fonts"
    fallback = os.pathsep.join(str(fonts / f) for f in ("LeelawUI.ttf", "arial.ttf"))
    env = dict(os.environ, KRILLA_RICH_OUT=str(out))
    env.setdefault("KRILLA_RICH_FONTS", fallback)
    suite.run(["cargo", "test", "--locked", "-p", "tests", "form::rich_text::adobe::"],
              suite.ROOT, out / "rust.log", env=env)
    rows = []
    for edition in ("1.7", "2.0"):
        folder = out / edition
        blank = PdfWriter()
        blank.pdf_header = "%PDF-" + edition
        for _ in range(2 if edition == "1.7" else 3):
            blank.add_blank_page(612, 792)
        blank.write(folder / "blank.pdf")
        suite.run(["cscript.exe", "//nologo", HERE / "driver.js"], folder, folder / "acrobat.log", timeout=120)
        rows.extend(compare(folder))
        external(folder, args.jar.resolve(), args.vera.resolve())
    with (out / "results.tsv").open("w", encoding="utf-8", newline="") as stream:
        writer = csv.DictWriter(stream, fieldnames=rows[0], delimiter="\t")
        writer.writeheader()
        writer.writerows(rows)
    report(out, rows)
    print(f"{len(rows)} fields, {sum(r['independent'] == 'match' for r in rows)} independent pairs")
    for key in ("read_feature", "edited_feature"):
        print(key, "not retained:", sum(not r[key] for r in rows))


if __name__ == "__main__":
    main()
