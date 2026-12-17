#!/usr/bin/env python3
"""Build store/index.json from store/apps-manifest.yaml. Stdlib + PyYAML only.
Rules: official sources only; every entry needs a SHA-256 or a declared verifier, else it is dropped and reported."""
import json, os, re, sys, urllib.request, pathlib
import yaml

ROOT = pathlib.Path(__file__).resolve().parents[2]
UA = {"User-Agent": "typhon-app-index"}
if os.environ.get("GITHUB_TOKEN"):
    UA["Authorization"] = "Bearer " + os.environ["GITHUB_TOKEN"]

def get(url):
    with urllib.request.urlopen(urllib.request.Request(url, headers=UA), timeout=30) as r:
        return json.load(r)

def github(app):
    rel = get(f"https://api.github.com/repos/{app['repo']}/releases/latest")
    rx = re.compile(app["asset_regex"])
    for a in rel.get("assets", []):
        if rx.search(a["name"]):
            d = a.get("digest") or ""
            if not d.startswith("sha256:"):
                raise ValueError("release asset has no sha256 digest")
            return {"version": rel["tag_name"], "url": a["browser_download_url"],
                    "sha256": d[7:], "size": a["size"], "verify": "sha256"}
    raise ValueError("no asset matches asset_regex")

def flathub(app):
    d = get(f"https://flathub.org/api/v2/appstream/{app['flathub_id']}")
    rel = (d.get("releases") or [{}])[0]
    return {"version": rel.get("version", "unknown"),
            "url": f"https://dl.flathub.org/repo/appstream/{app['flathub_id']}.flatpakref",
            "verify": "flatpak-ostree", "install": f"flatpak install flathub {app['flathub_id']}"}

def upstream(app):
    if not app.get("sha256"):
        raise ValueError("upstream entries need a reviewed sha256")
    return {"version": app["version"], "url": app["url"], "sha256": app["sha256"], "verify": "sha256"}

HANDLERS = {"github": github, "flathub": flathub, "upstream": upstream}

def main():
    src = yaml.safe_load((ROOT / "store/apps-manifest.yaml").read_text())
    out, dropped = [], []
    for app in src["apps"]:
        try:
            e = HANDLERS[app["source"]](app)
            out.append({"id": app["id"], "name": app["name"], "source": app["source"], **e})
        except Exception as ex:  # keep going; report instead of guessing
            dropped.append({"id": app["id"], "reason": str(ex)})
    # generated_at is intentionally omitted so an unchanged index produces no diff
    (ROOT / "store/index.json").write_text(json.dumps({"schema": 1, "apps": out}, indent=2, sort_keys=True) + "\n")
    (ROOT / "store/dropped.json").write_text(json.dumps(dropped, indent=2) + "\n")
    print(f"{len(out)} apps, {len(dropped)} dropped")
    return 0

if __name__ == "__main__":
    sys.exit(main())
