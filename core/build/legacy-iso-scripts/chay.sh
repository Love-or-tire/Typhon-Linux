#!/bin/bash
W=/home/phuc/typhon-100
rm -f "$W/done.status"
echo "Áp giao diện Typhon vào máy này. Cần mật khẩu sudo MỘT lần."
read -rp "Nhấn Enter rồi gõ mật khẩu..."
sudo bash "$W/apply-root.sh" 2>&1 | tee "$W/apply.log"
echo "${PIPESTATUS[0]}" > "$W/done.status"
sudo -k
