#!/usr/bin/env bash
# Typhon Linux — tường lửa mặc định (ufw).
#
# Mục tiêu: máy để-bàn/laptop cá nhân trên WiFi lạ vẫn an toàn.
#   - Chặn mọi kết nối ĐẾN theo mặc định (deny incoming).
#   - Cho mọi kết nối ĐI (allow outgoing) + loopback + luồng đã thiết lập.
#   - Giữ "Share ByHand" (airdrop) hoạt động với điện thoại qua LAN:
#     mở 5890/tcp, 5891/udp (discovery), 5353/udp (mDNS) CHỈ từ dải IP riêng.
#   - RDP (gnome-remote-desktop, 3389): chỉ cho nội bộ qua Tailscale
#     (100.64.0.0/10) + loopback, KHÔNG mở ra WiFi công cộng.
#
# Chạy: sudo bash scripts/typhon-firewall.sh
set -euo pipefail

if [[ $EUID -ne 0 ]]; then
  echo "Cần quyền root. Chạy: sudo bash $0" >&2
  exit 1
fi

if ! command -v ufw >/dev/null 2>&1; then
  echo "Không tìm thấy ufw." >&2
  exit 1
fi

# Bắt đầu từ trạng thái sạch, đã biết.
ufw --force reset >/dev/null

ufw default deny incoming
ufw default allow outgoing
ufw allow in on lo comment 'loopback'

# Share ByHand (airdrop) — chỉ từ dải mạng riêng (khớp is_lan_source của dịch vụ).
for net in 192.168.0.0/16 10.0.0.0/8 172.16.0.0/12 169.254.0.0/16; do
  ufw allow from "$net" to any port 5890 proto tcp comment 'airdrop http'
  ufw allow from "$net" to any port 5891 proto udp comment 'airdrop discovery'
  ufw allow from "$net" to any port 5353 proto udp comment 'mDNS'
done
# Discovery/mDNS qua IPv6 link-local.
ufw allow from fe80::/10 to any port 5891 proto udp comment 'airdrop discovery v6'
ufw allow from fe80::/10 to any port 5353 proto udp comment 'mDNS v6'

# RDP chỉ nội bộ: Tailscale VPN + loopback (lo đã mở ở trên). KHÔNG mở WiFi.
# Phải kèm card mạng: 100.64.0.0/10 cũng là dải CGNAT của nhà mạng, ai ở đó cũng mang được địa chỉ này.
ufw allow in on tailscale0 from 100.64.0.0/10 to any port 3389 comment 'RDP qua Tailscale'

ufw --force enable
echo
echo "===== TRẠNG THÁI TƯỜNG LỬA ====="
ufw status verbose
