#!/usr/bin/env python3
"""On-demand webcam hand-gesture worker for typhon-airdropd.
Only runs while camera is needed (~25-30s), freeing 100% of OpenCV/MediaPipe RAM when idle.
"""
import math
import sys
import time
import urllib.parse
import urllib.request
from pathlib import Path

MODEL_PATH = Path(__file__).resolve().parent / "hand_landmarker.task"
API_BASE = "http://127.0.0.1:5890"
VALID_MODES = ("sending", "waiting_receive")


def post_event(ev: str) -> None:
    try:
        q = urllib.parse.quote(ev, safe="")
        req = urllib.request.Request(f"{API_BASE}/api/cam-event?ev={q}", method="POST", data=b"")
        urllib.request.urlopen(req, timeout=1.5).read()
    except Exception:
        pass


# Heavy deps are imported after post_event exists, so a missing package
# (the 1.0.0 ISO ships no .venv) resets the daemon/UI instead of leaving
# the island stuck in "camera on".
try:
    import cv2
    import mediapipe as mp
    from mediapipe.tasks import python as mp_python
    from mediapipe.tasks.python import vision
except Exception as exc:  # ImportError or a broken binary wheel
    print(f"airdrop-cam: missing dependency: {exc}", file=sys.stderr)
    post_event("off")
    sys.exit(2)


def open_camera():
    """Try the first few V4L2 indices; laptops with IR cameras often expose
    the RGB sensor at index 1 or 2."""
    for idx in (0, 1, 2):
        cap = cv2.VideoCapture(idx)
        if cap.isOpened():
            ok, _ = cap.read()
            if ok:
                return cap
        cap.release()
    return None


def classify_hand(landmarks) -> str:
    wrist = landmarks[0]

    def dist(a, b) -> float:
        return math.hypot(a.x - b.x, a.y - b.y)

    thumb_open = dist(landmarks[4], landmarks[17]) > dist(landmarks[3], landmarks[17]) * 1.08
    fingers = [(8, 6), (12, 10), (16, 14), (20, 18)]
    other = sum(1 for tip, pip in fingers if dist(landmarks[tip], wrist) > dist(landmarks[pip], wrist) * 1.08)
    total = other + (1 if thumb_open else 0)
    if total >= 4:
        return "FIVE_FINGERS"
    if total <= 1:
        return "FIST"
    return "NEUTRAL"


def main() -> None:
    mode = sys.argv[1] if len(sys.argv) > 1 else "sending"
    if mode not in VALID_MODES:
        print(f"airdrop-cam: unknown mode {mode!r}", file=sys.stderr)
        post_event("off")
        sys.exit(2)
    try:
        timeout_sec = float(sys.argv[2]) if len(sys.argv) > 2 else 30.0
    except ValueError:
        timeout_sec = 30.0
    timeout_sec = min(max(timeout_sec, 5.0), 120.0)

    base_options = mp_python.BaseOptions(model_asset_path=str(MODEL_PATH))
    options = vision.HandLandmarkerOptions(
        base_options=base_options,
        running_mode=vision.RunningMode.VIDEO,
        num_hands=1,
        min_hand_detection_confidence=0.55,
        min_hand_presence_confidence=0.55,
        min_tracking_confidence=0.55,
    )
    try:
        landmarker = vision.HandLandmarker.create_from_options(options)
    except Exception as exc:  # model file missing or broken
        print(f"airdrop-cam: cannot load {MODEL_PATH}: {exc}", file=sys.stderr)
        post_event("off")
        sys.exit(1)

    cap = open_camera()
    if cap is None:
        # Tell the daemon the camera is off, or its UI keeps showing "camera on".
        print("airdrop-cam: no usable camera", file=sys.stderr)
        landmarker.close()
        post_event("off")
        return
    cap.set(cv2.CAP_PROP_BUFFERSIZE, 1)
    cap.set(cv2.CAP_PROP_FRAME_WIDTH, 320)
    cap.set(cv2.CAP_PROP_FRAME_HEIGHT, 240)
    cap.set(cv2.CAP_PROP_FPS, 30)

    deadline = time.monotonic() + timeout_sec
    armed_five_at = 0.0
    last_g = "NEUTRAL"
    consec = 0
    last_ts = -1
    read_failures = 0

    try:
        while time.monotonic() < deadline:
            ok, frame = cap.read()
            if not ok:
                read_failures += 1
                if read_failures > 150:  # ~5 s without frames: camera gone
                    print("airdrop-cam: camera stopped delivering frames", file=sys.stderr)
                    break
                time.sleep(0.03)
                continue
            read_failures = 0

            rgb = cv2.cvtColor(frame, cv2.COLOR_BGR2RGB)
            mp_img = mp.Image(image_format=mp.ImageFormat.SRGB, data=rgb)
            # detect_for_video() raises if timestamps are not strictly increasing.
            ts = max(int(time.monotonic() * 1000), last_ts + 1)
            last_ts = ts
            res = landmarker.detect_for_video(mp_img, ts)
            now = time.monotonic()

            if res.hand_landmarks:
                gesture = classify_hand(res.hand_landmarks[0])
                consec = consec + 1 if gesture == last_g else 1
                last_g = gesture
                if consec < 3:
                    time.sleep(0.02)
                    continue

                if mode == "waiting_receive" and gesture == "FIVE_FINGERS":
                    post_event("five_receive")
                    return
                elif mode == "sending":
                    if gesture == "FIVE_FINGERS":
                        if armed_five_at == 0.0:
                            post_event("five_send")
                        armed_five_at = now
                    elif gesture == "FIST" and armed_five_at > 0.0 and (now - armed_five_at <= 4.5):
                        post_event("fist_send")
                        return
            else:
                consec = 0
            time.sleep(0.025)
    finally:
        cap.release()
        landmarker.close()
        post_event("off")


if __name__ == "__main__":
    main()
