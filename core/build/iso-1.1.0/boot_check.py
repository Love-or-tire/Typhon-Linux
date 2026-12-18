#!/usr/bin/env python3
"""Boot a Typhon 1.1.0 ISO twice in QEMU and look inside it.

    boot_check.py out.iso OUTDIR

UEFI from a USB stick and BIOS from a CD. 1.0.0 prints no boot report (typhon-vmtest needs
one), so this opens a terminal on the live desktop and sends a report to the serial port.
Passes when the report arrives in both boots, the debrand layer is mounted and no unit failed.
"""
import json
import os
import pathlib
import re
import socket
import subprocess
import sys
import tempfile
import time

LAYER = "zz-typhon-desktop.squashfs"
OVMF = ("/usr/share/OVMF/OVMF_CODE_4M.fd", "/usr/share/OVMF/OVMF_CODE.fd")
REPORT = (
    'gnome-extensions list --enabled > /tmp/u; zsh --version >> /tmp/u; ls -a $HOME | xargs >> /tmp/u; ls $HOME/.local/share/org.gnome.Ptyxis/palettes | xargs echo palettes: >> /tmp/u; systemctl --user is-active typhon-skel | xargs echo skel: >> /tmp/u; dconf dump /org/gnome/Ptyxis/ | xargs echo ptyxis: >> /tmp/u; ps -u $USER -o comm= | sort -u | xargs >> /tmp/u; '
    'journalctl --user -b -o cat | grep -i -e "js error" -e "extension" | tail -n 40 >> /tmp/u; '
    'sudo sh -c "(echo report-start; cat /etc/issue; losetup -nO BACK-FILE; cat /tmp/u; '
    'echo failed: $(systemctl --failed --plain --no-legend --no-pager | cut -d. -f1,2 | cut -c1-60); '
    'journalctl -b -u anacron --no-pager -o cat; '
    'echo report-end) > /dev/ttyS0"\n'
)
PLAIN = {" ": "spc", "/": "slash", "-": "minus", ".": "dot", ";": "semicolon", "\n": "ret", ",": "comma", "=": "equal"}
SHIFT = {"@": "2", ">": "dot", "|": "backslash", '"': "apostrophe", "(": "9", ")": "0", "$": "4", ":": "semicolon"}


class Vm:
    def __init__(self, iso, mode, out):
        self.serial = out / f"{mode}.serial.log"
        self.out, self.mode = out, mode
        if mode == "uefi":
            code = next(p for p in OVMF if os.path.exists(p))
            boot = ["-drive", f"if=pflash,format=raw,readonly=on,file={code}",
                    "-drive", f"if=none,id=u,format=raw,readonly=on,file={iso}",
                    "-device", "qemu-xhci", "-device", "usb-storage,drive=u,bootindex=0"]
        else:
            boot = ["-cdrom", str(iso), "-boot", "d"]
        self.tmp = tempfile.TemporaryDirectory()
        path = f"{self.tmp.name}/qmp"
        self.proc = subprocess.Popen([
            "qemu-system-x86_64", "-enable-kvm", "-cpu", "host", "-m", "4096", "-smp", "4", "-vga", "none",
            "-device", "virtio-vga", "-display", "none", "-nic", "none", "-serial", f"file:{self.serial}",
            "-qmp", f"unix:{path},server=on,wait=off", *boot])
        for _ in range(50):
            try:
                self.sock = socket.socket(socket.AF_UNIX)
                self.sock.connect(path)
                break
            except OSError:
                time.sleep(0.2)
        self.io = self.sock.makefile("rw")
        self.io.readline()
        self.cmd("qmp_capabilities")

    def cmd(self, name, **args):
        self.io.write(json.dumps({"execute": name, "arguments": args}) + "\n")
        self.io.flush()
        while True:
            reply = json.loads(self.io.readline())
            if "error" in reply:
                raise RuntimeError(reply["error"]["desc"])
            if "return" in reply:
                return reply["return"]

    def key(self, *names):
        self.cmd("send-key", keys=[{"type": "qcode", "data": n} for n in names])
        time.sleep(0.12)

    def type(self, text):
        for c in text:
            if c in PLAIN:
                self.key(PLAIN[c])
            elif c in SHIFT or c.isupper():
                self.key("shift", SHIFT.get(c, c.lower()))
            else:
                self.key(c)

    def shot(self, name):
        self.cmd("screendump", filename=str(self.out / f"{self.mode}-{name}.png"), format="png")

    def close(self):
        self.proc.terminate()
        self.proc.wait()
        self.tmp.cleanup()


def boot(iso, mode, out):
    vm = Vm(iso, mode, out)
    try:
        time.sleep(70)
        vm.shot("desktop")
        for _ in range(3):  # a shortcut pressed while the desktop is busy can get lost
            vm.key("ctrl", "alt", "t")
            time.sleep(8)
            vm.type(REPORT)
            time.sleep(8)
            vm.shot("report")
            if b"report-end" in vm.serial.read_bytes():
                break
        # PROBE="ext1 ext2": turn each off in turn and take a picture, to see what draws a part of the top bar.
        for line in os.environ.get("PROBECMD", "").split(";;"):
            if line.strip():
                vm.type(line.strip() + "\n")
                time.sleep(5)
                vm.shot("cmd-" + str(abs(hash(line)) % 1000))
        for ext in os.environ.get("PROBE", "").split():
            vm.type(f"gnome-extensions disable {ext}\n")
            time.sleep(4)
            vm.shot("off-" + ext.split("@")[0])
    finally:
        vm.close()
    text = vm.serial.read_text("utf-8", "replace").replace("\r", "")
    report = re.search(r"report-start\n(.*)report-end", text, re.S)
    if not report:
        return ["no report: the desktop did not come up, see the screenshots"]
    body = report[1]
    print(f"== {mode}\n{body.strip()}")
    problems = []
    if LAYER not in body:
        problems.append("the debrand layer is not mounted")
    if "Ubuntu" in body:
        problems.append("the console still says Ubuntu")
    failed = re.search(r"failed:(.*)", body)
    if not failed or failed[1].strip():
        problems.append(f"failed units: {failed[1].strip() if failed else 'unknown'}")
    return problems


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    iso, out = pathlib.Path(sys.argv[1]).resolve(), pathlib.Path(sys.argv[2]).resolve()
    out.mkdir(parents=True, exist_ok=True)
    bad = False
    for mode in os.environ.get("MODES", "uefi bios").split():
        problems = boot(iso, mode, out)
        print(f"{mode}:", "; ".join(problems) or "PASS", flush=True)
        bad |= bool(problems)
    sys.exit(bad)


if __name__ == "__main__":
    main()
