//! One QEMU machine booting the ISO: UEFI, 4 CPUs, 4 GiB, KVM when the host has it.

use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};

use anyhow::{Context, Result};
use serde_json::json;

use crate::qmp::Qmp;

/// Where Debian's and Ubuntu's ovmf package puts the firmware.
const OVMF_CODE: &str = "/usr/share/OVMF/OVMF_CODE_4M.fd";
const OVMF_VARS: &str = "/usr/share/OVMF/OVMF_VARS_4M.fd";

pub enum Boot {
    /// Through the firmware and GRUB's default entry.
    Menu,
    /// Straight into the kernel, with the arguments of another GRUB entry.
    Kernel(Kernel),
}

pub struct Kernel {
    pub kernel: PathBuf,
    pub initrd: PathBuf,
    pub arguments: String,
}

pub struct Vm {
    qemu: Child,
    qmp: Qmp,
    dir: PathBuf,
}

impl Vm {
    pub fn start(iso: &Path, dir: &Path, boot: &Boot) -> Result<Self> {
        let vars = dir.join("vars.fd");
        fs::copy(OVMF_VARS, &vars)
            .with_context(|| format!("copy {OVMF_VARS}; is the package ovmf installed?"))?;
        let socket = dir.join("qmp.sock");

        let mut command = Command::new("qemu-system-x86_64");
        command.args(["-machine", "q35", "-smp", "4", "-m", "4096"]);
        if OpenOptions::new()
            .read(true)
            .write(true)
            .open("/dev/kvm")
            .is_ok()
        {
            command.args(["-accel", "kvm", "-cpu", "host"]);
        } else {
            eprintln!("WARNING: no access to /dev/kvm, the boot will be slow");
            command.args(["-accel", "tcg", "-cpu", "max"]);
        }
        command
            .args([
                "-drive",
                &format!("if=pflash,format=raw,readonly=on,file={OVMF_CODE}"),
            ])
            .args([
                "-drive",
                &format!("if=pflash,format=raw,file={}", escape(&vars)),
            ])
            .args([
                "-drive",
                &format!("media=cdrom,readonly=on,format=raw,file={}", escape(iso)),
            ])
            .args(["-boot", "d", "-device", "virtio-vga", "-display", "none"])
            .args(["-nic", "user,model=virtio-net-pci"])
            .args([
                "-serial",
                &format!("file:{}", escape(&dir.join("serial.log"))),
            ])
            .args([
                "-qmp",
                &format!("unix:{},server=on,wait=off", escape(&socket)),
            ]);
        if let Boot::Kernel(entry) = boot {
            command
                .arg("-kernel")
                .arg(&entry.kernel)
                .arg("-initrd")
                .arg(&entry.initrd)
                .args(["-append", &entry.arguments]);
        }
        let log = File::create(dir.join("qemu.log"))?;
        let mut qemu = command
            .stdin(Stdio::null())
            .stdout(log.try_clone()?)
            .stderr(log)
            .spawn()
            .context("start qemu-system-x86_64")?;
        match Qmp::connect(&socket) {
            Ok(qmp) => Ok(Self {
                qemu,
                qmp,
                dir: dir.to_path_buf(),
            }),
            Err(error) => {
                let _ = qemu.kill();
                let _ = qemu.wait();
                let log = fs::read_to_string(dir.join("qemu.log")).unwrap_or_default();
                Err(error.context(format!("QEMU did not start: {}", log.trim())))
            }
        }
    }

    /// What the guest wrote to its serial port so far.
    pub fn serial(&self) -> Result<String> {
        let data = fs::read(self.dir.join("serial.log")).context("read serial.log")?;
        Ok(String::from_utf8_lossy(&data).into_owned())
    }

    pub fn exited(&mut self) -> Result<Option<ExitStatus>> {
        Ok(self.qemu.try_wait()?)
    }

    pub fn screenshot(&mut self, name: &str) -> Result<PathBuf> {
        let path = self.dir.join(format!("{name}.png"));
        self.qmp
            .execute("screendump", json!({"filename": path, "format": "png"}))?;
        Ok(path)
    }

    /// Ends the machine; the live system has nothing to save.
    pub fn stop(mut self) {
        let _ = self.qmp.execute("quit", json!({}));
    }
}

impl Drop for Vm {
    fn drop(&mut self) {
        let _ = self.qemu.kill();
        let _ = self.qemu.wait();
        for file in ["vars.fd", "qmp.sock", "vmlinuz", "initrd"] {
            let _ = fs::remove_file(self.dir.join(file));
        }
    }
}

/// QEMU splits option values at commas; a doubled comma stands for one.
fn escape(path: &Path) -> String {
    path.to_string_lossy().replace(',', ",,")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commas_in_paths_are_doubled() {
        assert_eq!(escape(Path::new("/a,b/c.iso")), "/a,,b/c.iso");
    }
}
