#!/usr/bin/env python3
"""
Typhon Office local parser & saver (OOXML .docx/.xlsx/.pptx, .csv/.tsv, .odt/.ods/.odp, .rtf/.txt).
Uses Python 3 standard library only — zero external dependencies.
"""
import base64
import csv
import datetime
import io
import json
import mimetypes
import os
import posixpath
import re
import shutil
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
import zipfile
from html import escape

W_NS = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
R_NS = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
REL_NS = "http://schemas.openxmlformats.org/package/2006/relationships"
A_NS = "http://schemas.openxmlformats.org/drawingml/2006/main"
P_NS = "http://schemas.openxmlformats.org/presentationml/2006/main"
S_NS = "http://schemas.openxmlformats.org/spreadsheetml/2006/main"
WP_NS = "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"
PIC_NS = "http://schemas.openxmlformats.org/drawingml/2006/picture"
OD_TEXT_NS = "urn:oasis:names:tc:opendocument:xmlns:text:1.0"
OD_TABLE_NS = "urn:oasis:names:tc:opendocument:xmlns:table:1.0"
OD_DRAW_NS = "urn:oasis:names:tc:opendocument:xmlns:drawing:1.0"
OD_PRES_NS = "urn:oasis:names:tc:opendocument:xmlns:presentation:1.0"
OD_OFFICE_NS = "urn:oasis:names:tc:opendocument:xmlns:office:1.0"


def _local(tag):
    if "}" in tag:
        return tag.split("}", 1)[1]
    return tag


def _read_text_auto(path):
    with open(path, "rb") as f:
        raw = f.read()
    for enc in ("utf-8-sig", "utf-8", "cp1258", "cp1252", "latin-1"):
        try:
            return raw.decode(enc)
        except UnicodeDecodeError:
            continue
    return raw.decode("utf-8", errors="replace")


def _media_data_uri(zf, zip_path):
    try:
        data = zf.read(zip_path)
    except KeyError:
        return None
    mime, _ = mimetypes.guess_type(zip_path)
    if not mime:
        ext = os.path.splitext(zip_path)[1].lower()
        mime = {
            ".png": "image/png",
            ".jpg": "image/jpeg",
            ".jpeg": "image/jpeg",
            ".gif": "image/gif",
            ".webp": "image/webp",
            ".svg": "image/svg+xml",
            ".bmp": "image/bmp",
        }.get(ext, "application/octet-stream")
    if len(data) > 4 * 1024 * 1024:
        return None
    b64 = base64.b64encode(data).decode("ascii")
    return f"data:{mime};base64,{b64}"


def _parse_rels(zf, rels_path, base_dir):
    rels = {}
    if rels_path not in zf.namelist():
        return rels
    root = ET.fromstring(zf.read(rels_path))
    for rel in root:
        rid = rel.attrib.get("Id")
        target = rel.attrib.get("Target", "")
        target_mode = rel.attrib.get("TargetMode", "")
        rtype = rel.attrib.get("Type", "")
        if not rid:
            continue
        if target_mode == "External":
            rels[rid] = {"target": target, "external": True, "type": rtype}
        else:
            norm = posixpath.normpath(posixpath.join(base_dir, target)).lstrip("/")
            rels[rid] = {"target": norm, "external": False, "type": rtype}
    return rels


def parse_docx(path):
    with zipfile.ZipFile(path, "r") as zf:
        rels = _parse_rels(zf, "word/_rels/document.xml.rels", "word")
        doc_xml = ET.fromstring(zf.read("word/document.xml"))
        body = doc_xml.find(f"{{{W_NS}}}body")
        blocks = []
        word_count = 0
        para_count = 0
        table_count = 0

        def parse_runs(p_el):
            runs = []
            for child in p_el:
                lname = _local(child.tag)
                if lname == "r":
                    runs.extend(extract_run(child, None))
                elif lname == "hyperlink":
                    rid = child.attrib.get(f"{{{R_NS}}}id")
                    href = rels.get(rid, {}).get("target") if rid else None
                    for sub in child:
                        if _local(sub.tag) == "r":
                            runs.extend(extract_run(sub, href))
            return runs

        def extract_run(r_el, href):
            out = []
            rpr = r_el.find(f"{{{W_NS}}}rPr")
            bold = italic = underline = strike = False
            color = None
            size_pt = None
            if rpr is not None:
                bold = rpr.find(f"{{{W_NS}}}b") is not None and rpr.find(f"{{{W_NS}}}b").attrib.get(f"{{{W_NS}}}val", "1") != "0"
                italic = rpr.find(f"{{{W_NS}}}i") is not None and rpr.find(f"{{{W_NS}}}i").attrib.get(f"{{{W_NS}}}val", "1") != "0"
                u_el = rpr.find(f"{{{W_NS}}}u")
                underline = u_el is not None and u_el.attrib.get(f"{{{W_NS}}}val", "single") != "none"
                strike = rpr.find(f"{{{W_NS}}}strike") is not None
                c_el = rpr.find(f"{{{W_NS}}}color")
                if c_el is not None:
                    cv = c_el.attrib.get(f"{{{W_NS}}}val", "")
                    if cv and cv.lower() != "auto" and re.fullmatch(r"[0-9a-fA-F]{6}", cv):
                        color = f"#{cv}"
                sz_el = rpr.find(f"{{{W_NS}}}sz")
                if sz_el is not None:
                    try:
                        size_pt = int(sz_el.attrib.get(f"{{{W_NS}}}val", "0")) / 2.0
                    except ValueError:
                        pass

            for node in r_el:
                lname = _local(node.tag)
                if lname == "t" and node.text:
                    out.append({
                        "type": "text",
                        "text": node.text,
                        "bold": bold,
                        "italic": italic,
                        "underline": underline,
                        "strike": strike,
                        "color": color,
                        "sizePt": size_pt,
                        "href": href,
                    })
                elif lname == "tab":
                    out.append({"type": "text", "text": "    "})
                elif lname == "br":
                    out.append({"type": "br"})
                elif lname == "drawing":
                    for blip in node.iter(f"{{{A_NS}}}blip"):
                        rid = blip.attrib.get(f"{{{R_NS}}}embed")
                        if rid and rid in rels and not rels[rid]["external"]:
                            uri = _media_data_uri(zf, rels[rid]["target"])
                            if uri:
                                out.append({"type": "image", "src": uri})
            return out

        def parse_paragraph(p_el):
            nonlocal word_count, para_count
            ppr = p_el.find(f"{{{W_NS}}}pPr")
            style = "Normal"
            align = "left"
            is_list = False
            list_level = 0
            if ppr is not None:
                ps = ppr.find(f"{{{W_NS}}}pStyle")
                if ps is not None:
                    style = ps.attrib.get(f"{{{W_NS}}}val", "Normal")
                jc = ppr.find(f"{{{W_NS}}}jc")
                if jc is not None:
                    val = jc.attrib.get(f"{{{W_NS}}}val", "left")
                    if val in ("center", "right", "both", "justify"):
                        align = "justify" if val == "both" else val
                numpr = ppr.find(f"{{{W_NS}}}numPr")
                if numpr is not None:
                    is_list = True
                    ilvl = numpr.find(f"{{{W_NS}}}ilvl")
                    if ilvl is not None:
                        try:
                            list_level = int(ilvl.attrib.get(f"{{{W_NS}}}val", "0"))
                        except ValueError:
                            list_level = 0
            runs = parse_runs(p_el)
            text_joined = "".join(r.get("text", "") for r in runs if r["type"] == "text").strip()
            if text_joined:
                para_count += 1
                word_count += len(text_joined.split())
            return {
                "type": "paragraph",
                "style": style,
                "align": align,
                "isList": is_list,
                "listLevel": list_level,
                "runs": runs,
            }

        if body is not None:
            for el in body:
                lname = _local(el.tag)
                if lname == "p":
                    blocks.append(parse_paragraph(el))
                elif lname == "tbl":
                    table_count += 1
                    rows = []
                    for tr in el.findall(f"{{{W_NS}}}tr"):
                        row_cells = []
                        for tc in tr.findall(f"{{{W_NS}}}tc"):
                            cell_paras = [parse_paragraph(p) for p in tc.findall(f"{{{W_NS}}}p")]
                            row_cells.append(cell_paras)
                        if row_cells:
                            rows.append(row_cells)
                    blocks.append({"type": "table", "rows": rows})

        return {
            "ok": True,
            "kind": "word",
            "format": "docx",
            "blocks": blocks,
            "stats": {
                "words": word_count,
                "paragraphs": para_count,
                "tables": table_count,
            },
        }


def _col_to_index(col_str):
    idx = 0
    for ch in col_str:
        if "A" <= ch <= "Z":
            idx = idx * 26 + (ord(ch) - ord("A") + 1)
    return max(0, idx - 1)


def _index_to_col(idx):
    out = []
    n = idx + 1
    while n > 0:
        n, rem = divmod(n - 1, 26)
        out.append(chr(ord("A") + rem))
    return "".join(reversed(out))


def _split_cell_ref(ref):
    m = re.match(r"^([A-Za-z]+)(\d+)$", ref or "")
    if not m:
        return None, None
    return _col_to_index(m.group(1).upper()), int(m.group(2)) - 1


def parse_xlsx(path):
    with zipfile.ZipFile(path, "r") as zf:
        shared_strings = []
        if "xl/sharedStrings.xml" in zf.namelist():
            ss_root = ET.fromstring(zf.read("xl/sharedStrings.xml"))
            for si in ss_root:
                parts = [t.text or "" for t in si.iter(f"{{{S_NS}}}t")]
                shared_strings.append("".join(parts))

        wb_rels = _parse_rels(zf, "xl/_rels/workbook.xml.rels", "xl")
        wb_root = ET.fromstring(zf.read("xl/workbook.xml"))
        sheets_meta = []
        for sh in wb_root.iter(f"{{{S_NS}}}sheet"):
            name = sh.attrib.get("name", "Sheet")
            rid = sh.attrib.get(f"{{{R_NS}}}id")
            target = wb_rels.get(rid, {}).get("target")
            if target:
                sheets_meta.append((name, target))

        sheets = []
        for name, target in sheets_meta:
            if target not in zf.namelist():
                continue
            ws_root = ET.fromstring(zf.read(target))
            cells_map = {}
            max_r = 0
            max_c = 0
            sheet_data = ws_root.find(f"{{{S_NS}}}sheetData")
            if sheet_data is not None:
                for row_el in sheet_data.findall(f"{{{S_NS}}}row"):
                    r_attr = row_el.attrib.get("r")
                    default_r = int(r_attr) - 1 if r_attr and r_attr.isdigit() else max_r
                    auto_c = 0
                    for c_el in row_el.findall(f"{{{S_NS}}}c"):
                        ref = c_el.attrib.get("r", "")
                        col_i, row_i = _split_cell_ref(ref)
                        if col_i is None:
                            col_i, row_i = auto_c, default_r
                        auto_c = col_i + 1
                        max_r = max(max_r, row_i)
                        max_c = max(max_c, col_i)

                        ctype = c_el.attrib.get("t", "n")
                        f_el = c_el.find(f"{{{S_NS}}}f")
                        v_el = c_el.find(f"{{{S_NS}}}v")
                        is_el = c_el.find(f"{{{S_NS}}}is")
                        formula = f"={f_el.text}" if f_el is not None and f_el.text else ""
                        val = ""
                        if ctype == "s" and v_el is not None and v_el.text is not None:
                            try:
                                val = shared_strings[int(v_el.text)]
                            except (ValueError, IndexError):
                                val = v_el.text
                        elif ctype == "inlineStr" and is_el is not None:
                            val = "".join(t.text or "" for t in is_el.iter(f"{{{S_NS}}}t"))
                        elif ctype == "b" and v_el is not None:
                            val = "TRUE" if v_el.text == "1" else "FALSE"
                        elif v_el is not None and v_el.text is not None:
                            val = v_el.text
                        elif formula:
                            val = formula

                        if val != "" or formula != "":
                            cells_map[(row_i, col_i)] = {"v": val, "f": formula}

            row_count = min(max(max_r + 1, 1), 2000)
            col_count = min(max(max_c + 1, 1), 100)
            grid = []
            for r in range(row_count):
                row_vals = []
                for c in range(col_count):
                    cell = cells_map.get((r, c))
                    row_vals.append(cell if cell else {"v": "", "f": ""})
                grid.append(row_vals)
            sheets.append({"name": name, "rows": grid})

        return {
            "ok": True,
            "kind": "excel",
            "format": "xlsx",
            "editable": True,
            "sheets": sheets,
        }


def parse_csv(path):
    text = _read_text_auto(path)
    ext = os.path.splitext(path)[1].lower()
    delim = "\t" if ext == ".tsv" else ","
    if ext != ".tsv":
        try:
            sample = text[:4096]
            dialect = csv.Sniffer().sniff(sample, delimiters=",;\t|")
            delim = dialect.delimiter
        except csv.Error:
            delim = ","
    reader = csv.reader(io.StringIO(text), delimiter=delim)
    raw_rows = list(reader)
    max_c = max((len(r) for r in raw_rows), default=1)
    max_c = max(max_c, 1)
    grid = []
    for r in raw_rows[:5000]:
        padded = [{"v": c, "f": ""} for c in r] + [{"v": "", "f": ""}] * (max_c - len(r))
        grid.append(padded)
    if not grid:
        grid = [[{"v": "", "f": ""}]]
    return {
        "ok": True,
        "kind": "excel",
        "format": "tsv" if ext == ".tsv" else "csv",
        "delimiter": delim,
        "editable": True,
        "sheets": [{"name": os.path.basename(path), "rows": grid}],
    }


def parse_pptx(path):
    with zipfile.ZipFile(path, "r") as zf:
        pres_rels = _parse_rels(zf, "ppt/_rels/presentation.xml.rels", "ppt")
        slide_w = 9144000
        slide_h = 5143500
        slide_targets = []
        if "ppt/presentation.xml" in zf.namelist():
            pres_root = ET.fromstring(zf.read("ppt/presentation.xml"))
            sz_el = pres_root.find(f"{{{P_NS}}}sldSz")
            if sz_el is not None:
                try:
                    slide_w = max(1, int(sz_el.attrib.get("cx", slide_w)))
                    slide_h = max(1, int(sz_el.attrib.get("cy", slide_h)))
                except ValueError:
                    pass
            sld_id_lst = pres_root.find(f"{{{P_NS}}}sldIdLst")
            if sld_id_lst is not None:
                for sid in sld_id_lst.findall(f"{{{P_NS}}}sldId"):
                    rid = sid.attrib.get(f"{{{R_NS}}}id")
                    target = pres_rels.get(rid, {}).get("target")
                    if target:
                        slide_targets.append(target)

        if not slide_targets:
            slide_targets = sorted(
                n for n in zf.namelist()
                if re.fullmatch(r"ppt/slides/slide\d+\.xml", n)
            )

        slides = []
        for idx, s_path in enumerate(slide_targets, start=1):
            if s_path not in zf.namelist():
                continue
            s_dir = posixpath.dirname(s_path)
            s_base = posixpath.basename(s_path)
            s_rels = _parse_rels(zf, posixpath.join(s_dir, "_rels", f"{s_base}.rels"), s_dir)
            s_root = ET.fromstring(zf.read(s_path))

            elements = []
            sp_tree = s_root.find(f".//{{{P_NS}}}spTree")
            if sp_tree is not None:
                for node in sp_tree:
                    lname = _local(node.tag)
                    if lname == "sp":
                        box = _extract_xfrm(node, slide_w, slide_h)
                        paras = _extract_drawing_paras(node)
                        if paras:
                            elements.append({"type": "text", "box": box, "paragraphs": paras})
                    elif lname == "pic":
                        box = _extract_xfrm(node, slide_w, slide_h)
                        blip = node.find(f".//{{{A_NS}}}blip")
                        if blip is not None:
                            rid = blip.attrib.get(f"{{{R_NS}}}embed")
                            if rid and rid in s_rels and not s_rels[rid]["external"]:
                                uri = _media_data_uri(zf, s_rels[rid]["target"])
                                if uri:
                                    elements.append({"type": "image", "box": box, "src": uri})
                    elif lname == "graphicFrame":
                        box = _extract_xfrm(node, slide_w, slide_h)
                        tbl = node.find(f".//{{{A_NS}}}tbl")
                        if tbl is not None:
                            rows = []
                            for tr in tbl.findall(f"{{{A_NS}}}tr"):
                                row = []
                                for tc in tr.findall(f"{{{A_NS}}}tc"):
                                    txt = " ".join(
                                        t.text or "" for t in tc.iter(f"{{{A_NS}}}t")
                                    ).strip()
                                    row.append(txt)
                                rows.append(row)
                            if rows:
                                elements.append({"type": "table", "box": box, "rows": rows})

            notes_text = ""
            for rinfo in s_rels.values():
                if "notesSlide" in rinfo.get("type", "") or "notesSlide" in rinfo.get("target", ""):
                    np = rinfo["target"]
                    if np in zf.namelist():
                        n_root = ET.fromstring(zf.read(np))
                        notes_text = "\n".join(
                            "".join(t.text or "" for t in p.iter(f"{{{A_NS}}}t")).strip()
                            for p in n_root.iter(f"{{{A_NS}}}p")
                        ).strip()
                    break

            slides.append({
                "index": idx,
                "elements": elements,
                "notes": notes_text,
            })

        return {
            "ok": True,
            "kind": "powerpoint",
            "format": "pptx",
            "aspect": round(slide_w / slide_h, 4),
            "slides": slides,
        }


def _extract_xfrm(node, slide_w, slide_h):
    xfrm = node.find(f".//{{{A_NS}}}xfrm")
    if xfrm is None:
        xfrm = node.find(f".//{{{P_NS}}}xfrm")
    if xfrm is None:
        return {"x": 6, "y": 8, "w": 88, "h": 80}
    off = xfrm.find(f"{{{A_NS}}}off")
    ext = xfrm.find(f"{{{A_NS}}}ext")
    try:
        x = int(off.attrib.get("x", "0")) / slide_w * 100.0 if off is not None else 6.0
        y = int(off.attrib.get("y", "0")) / slide_h * 100.0 if off is not None else 8.0
        w = int(ext.attrib.get("cx", "0")) / slide_w * 100.0 if ext is not None else 88.0
        h = int(ext.attrib.get("cy", "0")) / slide_h * 100.0 if ext is not None else 20.0
    except ValueError:
        return {"x": 6, "y": 8, "w": 88, "h": 80}
    return {
        "x": round(max(0.0, min(98.0, x)), 2),
        "y": round(max(0.0, min(98.0, y)), 2),
        "w": round(max(5.0, min(100.0, w)), 2),
        "h": round(max(4.0, min(100.0, h)), 2),
    }


def _extract_drawing_paras(sp_node):
    tx_body = sp_node.find(f"{{{P_NS}}}txBody")
    if tx_body is None:
        return []
    nv = sp_node.find(f".//{{{P_NS}}}ph")
    ph_type = nv.attrib.get("type", "") if nv is not None else ""
    paras = []
    for p in tx_body.findall(f"{{{A_NS}}}p"):
        runs = []
        for child in p:
            lname = _local(child.tag)
            if lname in ("r", "fld"):
                t_el = child.find(f"{{{A_NS}}}t")
                if t_el is not None and t_el.text:
                    rpr = child.find(f"{{{A_NS}}}rPr")
                    bold = rpr is not None and rpr.attrib.get("b") == "1"
                    italic = rpr is not None and rpr.attrib.get("i") == "1"
                    sz = None
                    if rpr is not None and "sz" in rpr.attrib:
                        try:
                            sz = int(rpr.attrib["sz"]) / 100.0
                        except ValueError:
                            pass
                    runs.append({"text": t_el.text, "bold": bold, "italic": italic, "sizePt": sz})
            elif lname == "br":
                runs.append({"text": "\n", "bold": False, "italic": False, "sizePt": None})
        text = "".join(r["text"] for r in runs).strip()
        if text:
            paras.append({"phType": ph_type, "runs": runs})
    return paras


def parse_odf(path, ext):
    with zipfile.ZipFile(path, "r") as zf:
        root = ET.fromstring(zf.read("content.xml"))
        if ext == ".ods":
            sheets = []
            for tbl in root.iter(f"{{{OD_TABLE_NS}}}table"):
                name = tbl.attrib.get(f"{{{OD_TABLE_NS}}}name", "Sheet")
                rows = []
                for tr in tbl.findall(f"{{{OD_TABLE_NS}}}table-row"):
                    row = []
                    for tc in tr.findall(f"{{{OD_TABLE_NS}}}table-cell"):
                        repeat = int(tc.attrib.get(f"{{{OD_TABLE_NS}}}number-columns-repeated", "1"))
                        txt = " ".join("".join(p.itertext()) for p in tc.findall(f"{{{OD_TEXT_NS}}}p"))
                        for _ in range(min(repeat, 40)):
                            row.append({"v": txt, "f": ""})
                    while row and row[-1]["v"] == "":
                        row.pop()
                    if row or len(rows) < 20:
                        rows.append(row or [{"v": "", "f": ""}])
                sheets.append({"name": name, "rows": rows or [[{"v": "", "f": ""}]]})
            return {"ok": True, "kind": "excel", "format": "ods", "editable": False, "sheets": sheets}

        if ext == ".odp":
            slides = []
            for idx, page in enumerate(root.iter(f"{{{OD_DRAW_NS}}}page"), start=1):
                elements = []
                for frame in page.findall(f".//{{{OD_DRAW_NS}}}frame"):
                    paras = []
                    for p in frame.iter(f"{{{OD_TEXT_NS}}}p"):
                        txt = "".join(p.itertext()).strip()
                        if txt:
                            paras.append({"phType": "", "runs": [{"text": txt, "bold": False, "italic": False, "sizePt": None}]})
                    if paras:
                        elements.append({"type": "text", "box": {"x": 8, "y": 10 + len(elements) * 18, "w": 84, "h": 20}, "paragraphs": paras})
                slides.append({"index": idx, "elements": elements, "notes": ""})
            return {"ok": True, "kind": "powerpoint", "format": "odp", "aspect": 1.7778, "slides": slides}

        blocks = []
        words = 0
        paras = 0
        body_text = root.find(f".//{{{OD_OFFICE_NS}}}text")
        if body_text is not None:
            for el in body_text:
                lname = _local(el.tag)
                if lname in ("p", "h"):
                    txt = "".join(el.itertext())
                    if txt.strip():
                        paras += 1
                        words += len(txt.split())
                    style = f"Heading{el.attrib.get(f'{{{OD_TEXT_NS}}}outline-level', '1')}" if lname == "h" else "Normal"
                    blocks.append({
                        "type": "paragraph",
                        "style": style,
                        "align": "left",
                        "isList": False,
                        "listLevel": 0,
                        "runs": [{"type": "text", "text": txt}],
                    })
        return {"ok": True, "kind": "word", "format": "odt", "blocks": blocks, "stats": {"words": words, "paragraphs": paras, "tables": 0}}


def parse_plain_or_legacy(path, ext):
    kind = "word"
    if ext in (".xls",):
        kind = "excel"
    elif ext in (".ppt",):
        kind = "powerpoint"

    soffice = shutil.which("libreoffice") or shutil.which("soffice")
    if soffice and ext in (".doc", ".xls", ".ppt", ".rtf"):
        target_fmt = {".doc": "docx", ".rtf": "docx", ".xls": "xlsx", ".ppt": "pptx"}[ext]
        with tempfile.TemporaryDirectory(prefix="typhon-off-") as tmpdir:
            res = subprocess.run(
                [soffice, "--headless", "--convert-to", target_fmt, "--outdir", tmpdir, path],
                capture_output=True, text=True, timeout=25
            )
            converted = os.path.join(tmpdir, os.path.splitext(os.path.basename(path))[0] + "." + target_fmt)
            if res.returncode == 0 and os.path.exists(converted):
                if target_fmt == "docx":
                    return parse_docx(converted)
                if target_fmt == "xlsx":
                    return parse_xlsx(converted)
                if target_fmt == "pptx":
                    return parse_pptx(converted)

    if ext == ".rtf":
        raw = _read_text_auto(path)
        clean = re.sub(r"\{\\[^{}]*\}|\\[a-zA-Z]+-?\d*\s?|[{}]", "", raw)
        blocks = [
            {"type": "paragraph", "style": "Normal", "align": "left", "isList": False, "listLevel": 0,
             "runs": [{"type": "text", "text": line}]}
            for line in clean.splitlines() if line.strip()
        ]
        return {"ok": True, "kind": "word", "format": "rtf", "blocks": blocks, "stats": {"words": len(clean.split()), "paragraphs": len(blocks), "tables": 0}}

    if ext == ".txt":
        raw = _read_text_auto(path)
        blocks = [
            {"type": "paragraph", "style": "Normal", "align": "left", "isList": False, "listLevel": 0,
             "runs": [{"type": "text", "text": line}]}
            for line in raw.splitlines()
        ]
        return {"ok": True, "kind": "word", "format": "txt", "blocks": blocks, "stats": {"words": len(raw.split()), "paragraphs": len(blocks), "tables": 0}}

    with open(path, "rb") as f:
        data = f.read(1024 * 1024)
    chunks = re.findall(rb"[\x20-\x7e\r\n\t]{6,}", data)
    text_lines = []
    for c in chunks[:500]:
        s = c.decode("ascii", errors="ignore").strip()
        if s and not re.fullmatch(r"[A-Za-z0-9+/=]{24,}", s):
            text_lines.append(s)
    blocks = [
        {"type": "paragraph", "style": "Normal", "align": "left", "isList": False, "listLevel": 0,
         "runs": [{"type": "text", "text": line}]}
        for line in text_lines
    ]
    return {
        "ok": True,
        "kind": kind,
        "format": ext.lstrip("."),
        "legacyFallback": True,
        "blocks": blocks,
        "stats": {"words": sum(len(l.split()) for l in text_lines), "paragraphs": len(blocks), "tables": 0},
    }


def parse_file(path):
    path = os.path.abspath(path)
    if not os.path.isfile(path):
        return {"ok": False, "error": f"File not found: {path}"}
    ext = os.path.splitext(path)[1].lower()
    stat = os.stat(path)
    base_meta = {
        "path": path,
        "filename": os.path.basename(path),
        "ext": ext,
        "sizeBytes": stat.st_size,
    }
    try:
        if ext in (".docx", ".docm", ".dotx", ".dotm"):
            res = parse_docx(path)
        elif ext in (".xlsx", ".xlsm", ".xltx", ".xltm"):
            res = parse_xlsx(path)
            # Saving writes a plain .xlsx: it would drop the macros or turn a template into a workbook.
            if ext != ".xlsx" and isinstance(res, dict):
                res["editable"] = False
        elif ext in (".csv", ".tsv"):
            res = parse_csv(path)
        elif ext in (".pptx", ".pptm", ".ppsx", ".ppsm", ".potx"):
            res = parse_pptx(path)
        elif ext in (".odt", ".ods", ".odp"):
            res = parse_odf(path, ext)
        else:
            res = parse_plain_or_legacy(path, ext)
        res.update(base_meta)
        return res
    except Exception as exc:
        return {"ok": False, "error": str(exc), **base_meta}


def save_spreadsheet(path, payload):
    path = os.path.abspath(path)
    ext = os.path.splitext(path)[1].lower()
    sheets = payload.get("sheets") or []
    if not sheets:
        return {"ok": False, "error": "No sheet data"}

    if ext in (".csv", ".tsv"):
        delim = "\t" if ext == ".tsv" else payload.get("delimiter", ",")
        rows = sheets[0].get("rows", [])
        with open(path, "w", encoding="utf-8", newline="") as f:
            writer = csv.writer(f, delimiter=delim)
            for row in rows:
                writer.writerow([cell.get("v", "") if isinstance(cell, dict) else str(cell) for cell in row])
        return {"ok": True, "path": path}

    if ext == ".xlsx":
        _write_xlsx(path, sheets)
        return {"ok": True, "path": path}

    return {"ok": False, "error": f"Saving {ext} is not supported"}


def _write_xlsx(path, sheets):
    shared_strings = []
    ss_index = {}

    def intern(s):
        if s not in ss_index:
            ss_index[s] = len(shared_strings)
            shared_strings.append(s)
        return ss_index[s]

    sheet_xmls = []
    for sheet in sheets:
        rows = sheet.get("rows", [])
        parts = [
            '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>',
            '<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>',
        ]
        for r_idx, row in enumerate(rows, start=1):
            row_cells = []
            for c_idx, cell in enumerate(row):
                v = cell.get("v", "") if isinstance(cell, dict) else str(cell)
                f = cell.get("f", "") if isinstance(cell, dict) else ""
                if v == "" and f == "":
                    continue
                ref = f"{_index_to_col(c_idx)}{r_idx}"
                if f.startswith("="):
                    f_xml = f"<f>{escape(f[1:])}</f>"
                    v_xml = f"<v>{escape(str(v))}</v>" if v != "" and _is_number(v) else ""
                    row_cells.append(f'<c r="{ref}">{f_xml}{v_xml}</c>')
                elif _is_number(v):
                    row_cells.append(f'<c r="{ref}"><v>{escape(str(v))}</v></c>')
                else:
                    idx = intern(str(v))
                    row_cells.append(f'<c r="{ref}" t="s"><v>{idx}</v></c>')
            if row_cells:
                parts.append(f'<row r="{r_idx}">{"".join(row_cells)}</row>')
        parts.append("</sheetData></worksheet>")
        sheet_xmls.append("".join(parts))

    ss_xml = [
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>',
        f'<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="{len(shared_strings)}" uniqueCount="{len(shared_strings)}">',
    ]
    for s in shared_strings:
        ss_xml.append(f"<si><t>{escape(s)}</t></si>")
    ss_xml.append("</sst>")

    wb_sheets = []
    wb_rels = [
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>',
        '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">',
    ]
    ct_overrides = []
    for i, sh in enumerate(sheets, start=1):
        name = escape(str(sh.get("name", f"Sheet{i}"))[:31])
        wb_sheets.append(f'<sheet name="{name}" sheetId="{i}" r:id="rId{i}"/>')
        wb_rels.append(
            f'<Relationship Id="rId{i}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet{i}.xml"/>'
        )
        ct_overrides.append(
            f'<Override PartName="/xl/worksheets/sheet{i}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>'
        )
    ss_rid = len(sheets) + 1
    wb_rels.append(
        f'<Relationship Id="rId{ss_rid}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings.xml"/>'
    )
    wb_rels.append("</Relationships>")

    wb_xml = (
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
        '<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" '
        'xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">'
        f'<sheets>{"".join(wb_sheets)}</sheets></workbook>'
    )
    root_rels = (
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
        '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
        '<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>'
        '</Relationships>'
    )
    ct_xml = (
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
        '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
        '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
        '<Default Extension="xml" ContentType="application/xml"/>'
        '<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>'
        '<Override PartName="/xl/sharedStrings.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml"/>'
        f'{"".join(ct_overrides)}</Types>'
    )

    tmp_path = path + ".tmp"
    with zipfile.ZipFile(tmp_path, "w", compression=zipfile.ZIP_DEFLATED) as zf:
        zf.writestr("[Content_Types].xml", ct_xml)
        zf.writestr("_rels/.rels", root_rels)
        zf.writestr("xl/workbook.xml", wb_xml)
        zf.writestr("xl/_rels/workbook.xml.rels", "".join(wb_rels))
        zf.writestr("xl/sharedStrings.xml", "".join(ss_xml))
        for i, sxml in enumerate(sheet_xmls, start=1):
            zf.writestr(f"xl/worksheets/sheet{i}.xml", sxml)
    os.replace(tmp_path, path)


def _is_number(val):
    try:
        float(val)
        return not (val.lower() in ("nan", "inf", "-inf"))
    except ValueError:
        return False


def main():
    if len(sys.argv) < 3:
        print(json.dumps({"ok": False, "error": "Usage: office_parser.py <parse|save> <path>"}))
        return 1
    cmd = sys.argv[1]
    target = sys.argv[2]
    if cmd == "parse":
        res = parse_file(target)
        print(json.dumps(res, ensure_ascii=False))
        return 0 if res.get("ok") else 1
    if cmd == "save":
        payload = json.loads(sys.stdin.read())
        res = save_spreadsheet(target, payload)
        print(json.dumps(res, ensure_ascii=False))
        return 0 if res.get("ok") else 1
    print(json.dumps({"ok": False, "error": f"Unknown command: {cmd}"}))
    return 1


if __name__ == "__main__":
    sys.exit(main())
