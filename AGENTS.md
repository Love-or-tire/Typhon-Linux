# Quy tắc Dự án Typhon Linux & Định tuyến Mô hình Antigravity (AGENTS.md)

## 1. Quy tắc Ngôn ngữ & Giao diện Phản hồi
- **Ngôn ngữ giao tiếp chính**: Luôn trao đổi, lập kế hoạch, báo cáo và chú thích tiến trình bằng **tiếng Việt** tự nhiên, rõ ràng, súc tích.
- **Agent UI Elements**: Mọi trạng thái trực tiếp (`update_focus`), danh sách bước (`update_steps`), `toolSummary`, câu hỏi trắc nghiệm và tài liệu `Artifacts` đều viết bằng **tiếng Việt**.
- **Thuật ngữ kỹ thuật**: Giữ nguyên các thuật ngữ kỹ thuật chuẩn (PAM, fprintd, GNOME Shell, Wayland, overlayfs, RAUC, systemd-sysupdate, Cloudflare R2, SAST/SCA, Rust crates...).

## 2. Định tuyến Mô hình Antigravity, Swarm & Hiệu suất Token (Mandatory Model Routing)
Áp dụng xuyên suốt trên Antigravity App, Antigravity CLI (`agy`), Antigravity IDE và Remote Agents:

1. **Default Entry Tier**:
   - Luôn khởi đầu tác vụ bằng **Gemini 4 Hydrogen (`low` thinking level)** khi quét tệp, đọc log (`journalctl`), tìm kiếm mã nguồn, phân loại vấn đề và chỉnh sửa nhỏ.
2. **Parallel Execution (`/swarm` / Subagents / Orchestrator)**:
   - Tách các hạng mục độc lập (UI theme, extensions, `.desktop`/MIME, scripts đóng gói, CI/CD workflows) cho các subagents chạy song song ở phân khúc nhẹ; coordinator chịu trách nhiệm hợp nhất và kiểm chứng không lỗi.
3. **Progressive Escalation by Complexity**:
   - *Scanning, logs, search, routine edits, boilerplate*: **Gemini 4 Hydrogen (`low` / `medium`)**.
   - *Feature implementation, medium bug fixes, multi-file refactors*: **Gemini 4 Hydrogen (`high`)** hoặc **Gemini 4 Argon (`medium` / `high`)**.
   - *Deep OS architecture, PAM/fprintd/shell integration, hard debugging, cybersecurity auditing, Immutable A/B design, Rust architecture*: Leo thang lên **Gemini 4 Carbon (`high` — hard ceiling)**.
4. **Efficiency Rule**:
   - Đạt chất lượng kỹ thuật cao nhất với lượng token tối thiểu — chỉ đọc đúng tệp/dòng cần thiết, không dùng Carbon cho tác vụ mà Hydrogen xử lý tốt.
