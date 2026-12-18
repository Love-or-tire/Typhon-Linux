#!/usr/bin/env python3
"""Make a Typhon 1.0.0 ISO without Ubuntu branding.

Reads the original ISO, never writes to it. No root needed: every change goes into one
small squashfs layer that casper stacks on top of /casper/filesystem.squashfs.

    debrand_iso.py typhon-1.0.0-amd64.iso out.iso [--work DIR]
    debrand_iso.py --check out.iso

Needs: python3, squashfs-tools, xorriso, imagemagick, cpio, and 10 GB in /var/tmp.
"""
import argparse
import base64
import hashlib
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile

ISO_SHA256 = "c26d1536592274594a95882cdafe9656410e567fd25f1e85829493e8595e4677"
LAYER = "zz-typhon-debrand.squashfs"  # must sort after filesystem.squashfs
EARLY = "typhon-debrand.cpio"  # extra initrd, GRUB appends it to /casper/initrd
LOGO = "usr/share/pixmaps/typhon-logo.png"
TEXT_LOGO = "usr/share/pixmaps/typhon-gdm-logo.png"
TEXT_THEME = "usr/share/plymouth/themes/ubuntu-text/ubuntu-text.plymouth"

# Files whose picture is the Ubuntu logo (or, for WhiteSur start-here, the Apple logo).
LOGO_FILES = re.compile(
    r"^usr/share/("
    r"icons/(Yaru[^/]*|WhiteSur-red(-dark)?|HighContrast|hicolor)/.*/"
    r"(start-here(-symbolic)?|ubuntu-initial-setup|preferences-ubuntu-panel(-symbolic)?"
    r"|distributor-logo-[a-z]*ubuntu(-[a-z]+)?|softwarecenter-ubuntu|qtcreatorubuntu|ubuntuone)\.(png|svg)"
    r"|themes/WhiteSur-Dark-red/unity/modes/ubuntu-square\.svg"
    r"|grub/themes/whitesur/icons/[a-z]*ubuntu[A-Z]*\.png"
    r"|help/C/gnome-help/figures/ubuntu-logo\.png"
    r"|pixmaps/ubuntu-logo\.svg"
    r"|plymouth/themes/spinner/bgrt-fallback\.png)$"
)
TEXT_LOGO_FILES = re.compile(r"^usr/share/pixmaps/ubuntu-logo-text(-dark)?\.(png|svg)$")

# Removed from the image (whiteouts).
REMOVE = re.compile(
    r"^(usr/share/backgrounds/Stonking_Stingray_[^/]+"
    r"|usr/share/gnome-background-properties/(stonking|ubuntu)-wallpapers\.xml"
    r"|etc/xdg/autostart/ubuntu-advantage-notification\.desktop"
    r"|etc/update-motd\.d/(10-help-text|50-motd-news|91-contract-ua-esm-status))$"
)
# Settings still name these files, so they stay as links to the Typhon wallpaper.
WALLPAPER_LINKS = (
    "warty-final-ubuntu.png",
    "ubuntu-wallpaper-d.png",
    "ubuntu-default-greyscale-wallpaper.png",
)

# Units that fail in 1.0.0 or that send data out without asking (docs/RUST-PLAN.md 1.4).
MASK = (
    "cloud-init-local.service", "cloud-init-main.service", "cloud-init-network.service",
    "cloud-config.service", "cloud-final.service", "cloud-init-hotplugd.socket",
    "grub-initrd-fallback.service", "sssd.service", "sssd-autofs.socket", "sssd-nss.socket",
    "sssd-pac.socket", "sssd-pam.socket", "sssd-ssh.socket", "sssd-sudo.socket",
    "ubuntu-advantage.service", "tyhelp-telemetry.timer", "typhon-share-ble.service",
    # Only for the maker's own laptop, or meaningless on a read-only live system.
    "dell-ac-bypass-charge.service", "grub2-common.service", "casper-md5check.service",
    # casper replaces anacron with `true` on a live system, and uutils' `true` refuses the name.
    "anacron.service", "anacron.timer",
)
# Mount units for snaps whose files are not in the image: each one fails at every boot.
SNAP_MOUNT = re.compile(r"^etc/systemd/system/(snap-[^/]+\.mount)$")

TEXT_FILES = {
    "etc/issue": "Typhon 1.0.0 \\n \\l\n\n",
    "etc/issue.net": "Typhon 1.0.0\n",
    TEXT_THEME: (
        "[Plymouth Theme]\nName=Typhon Text\nDescription=Text mode theme\n"
        "ModuleName=ubuntu-text\n\n[ubuntu-text]\ntitle=Typhon 1.0.0\n"
        "black=0x0b0b0d\nwhite=0xffffff\nbrown=0xe0123c\nblue=0x8a8a90\n"
    ),
}


def run(*cmd, **kw):
    return subprocess.run([str(c) for c in cmd], check=True, **kw)


def out(*cmd):
    return run(*cmd, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL).stdout


def sha256(path):
    with open(path, "rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def extract(iso, work, *paths):
    args = []
    for p in paths:
        dest = work / pathlib.PurePath(p).name
        dest.unlink(missing_ok=True)
        args += ["-extract", p, dest]
    run("xorriso", "-osirrox", "on", "-indev", iso, *args, stderr=subprocess.DEVNULL)


def listing(squashfs):
    """What a squashfs holds: {path: type letter as in ls -l}."""
    entries = {}
    text = out("unsquashfs", "-lln", squashfs).decode("utf-8", "surrogateescape")
    for line in text.splitlines():
        m = re.match(r"^([-lcd])\S{9} .*? squashfs-root/(.*)$", line)
        if m:
            entries[m[2].split(" -> ")[0]] = m[1]
    return entries


def size_of(path):
    """Pixel size; for an SVG the width/height (or viewBox) it declares."""
    if path.suffix == ".png":
        w, h = out("identify", "-format", "%w %h", path).split()
        return int(w), int(h)
    tag = re.search(r"<svg\b[^>]*>", path.read_text("utf-8", "replace"), re.S)
    text = tag[0] if tag else ""
    dims = [re.search(rf'\b{k}="([\d.]+)(?:px)?"', text) for k in ("width", "height")]
    if all(dims):
        return tuple(max(1, round(float(d[1]))) for d in dims)
    box = re.search(r'viewBox="([^"]+)"', text)
    if box:
        return tuple(max(1, round(float(v))) for v in box[1].replace(",", " ").split()[2:4])
    return 16, 16


def masked_units(entries):
    return [*MASK, *sorted(m[1] for m in map(SNAP_MOUNT.match, entries) if m)]


def svg_embed(png, w, h):
    data = base64.b64encode(png).decode()
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">'
            f'<image width="{w}" height="{h}" href="data:image/png;base64,{data}"/></svg>\n')


def svg_symbolic(logo, w, h, n=96):
    """The white dragon as one path, so GTK can recolour it like any symbolic icon."""
    gray = out("magick", logo, "-background", "black", "-flatten", "-shave", "12%x12%",
               "-resize", f"{n}x{n}!", "-colorspace", "gray", "-depth", "8", "gray:-")
    path = []
    for y in range(n):
        x = 0
        while x < n:
            start = x
            while x < n and gray[y * n + x] > 127:
                x += 1
            if x > start:
                path.append(f"M{start} {y}h{x - start}v1h-{x - start}z")
            x += 1
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="-6 -6 {n + 12} {n + 12}">'
            f'<path fill="#808080" d="{"".join(path)}"/></svg>\n')


def write(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.unlink(missing_ok=True)
    path.write_bytes(data.encode() if isinstance(data, str) else data)


def draw_logos(layer, src, logos, text_logos):
    logo, text_logo = src / LOGO, src / TEXT_LOGO
    big = out("magick", logo, "-resize", "256x256", "png:-")
    for p in logos:
        w, h = size_of(src / p)
        if p.endswith("-symbolic.svg"):
            write(layer / p, svg_symbolic(logo, w, h))
        elif p.endswith(".svg"):
            write(layer / p, svg_embed(big, w, h))
        else:
            write(layer / p, out("magick", logo, "-resize", f"{w}x{h}", "-background", "none",
                                 "-gravity", "center", "-extent", f"{w}x{h}", "png:-"))
    for p in text_logos:
        # The plain variant is for light backgrounds: darken the word, keep the dragon.
        dark_word = [] if "-dark" in p else [
            "-region", "192x56+68+0", "-fill", "#1d1d1f", "-colorize", "100", "+region"]
        png = out("magick", text_logo, *dark_word, "png:-")
        write(layer / p, svg_embed(png, 260, 56) if p.endswith(".svg") else png)


def build_layer(base, work):
    entries = listing(base)
    files = [p for p, t in entries.items() if t == "-"]
    logos = [p for p in files if LOGO_FILES.match(p)]
    text_logos = [p for p in files if TEXT_LOGO_FILES.match(p)]
    removed = sorted(p for p in entries if REMOVE.match(p))
    if not logos or not text_logos or not removed:
        sys.exit("error: this image does not look like Typhon 1.0.0 (nothing to replace)")
    src, layer = work / "src", work / "layer"
    for d in (src, layer):
        shutil.rmtree(d, ignore_errors=True)
    names = work / "extract.txt"
    names.write_text("\n".join([LOGO, TEXT_LOGO, *logos, *text_logos]) + "\n")
    run("unsquashfs", "-q", "-n", "-no-xattrs", "-d", src, "-ef", names, base, stdout=subprocess.DEVNULL)

    draw_logos(layer, src, logos, text_logos)
    for p, text in TEXT_FILES.items():
        write(layer / p, text)
    for name in WALLPAPER_LINKS:
        link = layer / "usr/share/backgrounds" / name
        link.parent.mkdir(parents=True, exist_ok=True)
        link.symlink_to("typhon/typhon-wallpaper.png")
    units = layer / "etc/systemd/system"
    units.mkdir(parents=True)
    masked = masked_units(entries)
    for unit in masked:
        (units / unit).symlink_to("/dev/null")
    for p in removed:
        (layer / p).parent.mkdir(parents=True, exist_ok=True)
    whiteouts = work / "whiteouts.txt"
    whiteouts.write_text("".join(f'"{p}" c 000 0 0 0 0\n' for p in removed))

    layer.chmod(0o755)
    for f in layer.rglob("*"):
        if not f.is_symlink():
            f.chmod(0o755 if f.is_dir() else 0o644)
    target = work / LAYER
    run("mksquashfs", layer, target, "-all-root", "-no-xattrs", "-comp", "zstd", "-pf", whiteouts,
        "-noappend", "-quiet", "-no-progress", "-mkfs-time", "0", "-all-time", "0")
    print(f"layer: {len(logos)} logos, {len(text_logos)} text logos, "
          f"{len(removed)} removed, {len(masked)} units masked", flush=True)


def build_early(work):
    """A cpio that replaces the text boot theme and the text logo inside the initrd."""
    root = work / "early"
    shutil.rmtree(root, ignore_errors=True)
    picture = "usr/share/pixmaps/ubuntu-logo-text-dark.png"
    write(root / TEXT_THEME, TEXT_FILES[TEXT_THEME])
    write(root / picture, (work / "layer" / picture).read_bytes())
    names = sorted(str(p.relative_to(root)) for p in root.rglob("*"))
    for p in root.rglob("*"):
        p.chmod(0o755 if p.is_dir() else 0o644)
    with open(work / EARLY, "wb") as f:
        run("cpio", "-o", "-H", "newc", "--owner=0:0", "--quiet", "--reproducible",
            cwd=root, input="\n".join(names).encode() + b"\n", stdout=f)


def build(iso, dest, work):
    if dest.exists():
        sys.exit(f"error: {dest} exists, not overwriting it")
    if sha256(iso) != ISO_SHA256:
        sys.exit(f"error: {iso} is not the released Typhon 1.0.0 ISO (SHA-256 differs)")
    extract(iso, work, "/casper/filesystem.squashfs", "/boot/grub/grub.cfg")
    base = work / "filesystem.squashfs"
    build_layer(base, work)
    base.unlink()
    build_early(work)
    cfg = work / "grub.cfg"
    cfg.chmod(0o644)
    text, n = re.subn(r"(?m)^([ \t]*initrd /casper/initrd)[ \t]*$", rf"\1 /casper/{EARLY}", cfg.read_text())
    if n == 0:
        sys.exit("error: no initrd line in grub.cfg")
    cfg.write_text(text)
    part = dest.with_name(dest.name + ".part")
    part.unlink(missing_ok=True)
    # The original also carries an HFS+ tree for old Macs. Replaying it makes xorriso lay the
    # HFS+ partition over the EFI one and fail, so it is left out; BIOS and UEFI boot stay.
    run("xorriso", "-indev", iso, "-outdev", part, "-boot_image", "any", "replay", "-hfsplus", "off",
        "-map", work / LAYER, f"/casper/{LAYER}", "-map", work / EARLY, f"/casper/{EARLY}",
        "-map", cfg, "/boot/grub/grub.cfg")
    part.rename(dest)


def check(iso, work):
    """Re-read the finished ISO and fail if a branded file is still visible."""
    extract(iso, work, "/casper/filesystem.squashfs", f"/casper/{LAYER}", f"/casper/{EARLY}", "/boot/grub/grub.cfg")
    base, top = listing(work / "filesystem.squashfs"), listing(work / LAYER)
    (work / "filesystem.squashfs").unlink()
    bad = []
    for p, t in base.items():
        if t == "-" and (LOGO_FILES.match(p) or TEXT_LOGO_FILES.match(p)) and top.get(p) != "-":
            bad.append(p)
        if REMOVE.match(p) and top.get(p) != "c":
            bad.append(p)
    bad += [p for p in TEXT_FILES if top.get(p) != "-"]
    bad += [f"unit {u}" for u in masked_units(base) if top.get(f"etc/systemd/system/{u}") != "l"]
    if EARLY not in (work / "grub.cfg").read_text():
        bad.append("grub.cfg")
    for p in bad:
        print("still branded:", p)
    print("check:", "FAILED" if bad else f"ok, {len(top)} entries in the layer", flush=True)
    return not bad


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("iso", type=pathlib.Path)
    ap.add_argument("dest", type=pathlib.Path, nargs="?")
    ap.add_argument("--check", action="store_true", help="only check a finished ISO")
    ap.add_argument("--work", type=pathlib.Path, help="keep the intermediate files here")
    a = ap.parse_args()
    if a.check == bool(a.dest):
        ap.error("give IN.iso OUT.iso, or --check ISO")
    with tempfile.TemporaryDirectory(dir="/var/tmp") as tmp:
        work = (a.work or pathlib.Path(tmp)).resolve()
        work.mkdir(parents=True, exist_ok=True)
        if not a.check:
            build(a.iso, a.dest, work)
        ok = check(a.dest or a.iso, work)
    if not ok:
        sys.exit(1)
    if a.dest:
        digest = sha256(a.dest)
        a.dest.with_name(a.dest.name + ".sha256").write_text(f"{digest}  {a.dest.name}\n")
        print(digest, a.dest)


if __name__ == "__main__":
    main()
