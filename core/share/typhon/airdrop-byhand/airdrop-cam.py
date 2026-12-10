#!/usr/bin/env python3
"""On-demand webcam hand-gesture worker for typhon-airdropd.
Only runs while camera is needed (~25-30s), freeing 100% of OpenCV/MediaPipe RAM when idle.
"""
import math
import sys
import time
import urllib.request
from pathlib import Path

import cv2
import mediapipe as mp
from mediapipe.tasks import python as mp_python
from mediapipe.tasks.python import vision

MODEL_PATH = Path(__file__).resolve().parent / "hand_landmarker.task"
API_BASE = "http://127.0.0.1:5890"


def post_event(ev: str) -> None:
    try:
        req = urllib.request.Request(f"{API_BASE}/api/cam-event?ev={ev}", method="POST", data=b"")
        urllib.request.urlopen(req, timeout=1.5).read()
    except Exception:
        pass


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
    timeout_sec = float(sys.argv[2]) if len(sys.argv) > 2 else 30.0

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

    cap = cv2.VideoCapture(0)
    cap.set(cv2.CAP_PROP_BUFFERSIZE, 1)
    cap.set(cv2.CAP_PROP_FRAME_WIDTH, 320)
    cap.set(cv2.CAP_PROP_FRAME_HEIGHT, 240)
    cap.set(cv2.CAP_PROP_FPS, 30)
    if not cap.isOpened():
        # Tell the daemon the camera is off, or its UI keeps showing "camera on".
        landmarker.close()
        post_event("off")
        return

    deadline = time.monotonic() + timeout_sec
    armed_five_at = 0.0
    last_g = "NEUTRAL"
    consec = 0

    try:
        while time.monotonic() < deadline:
            ok, frame = cap.read()
            if not ok:
                time.sleep(0.03)
                continue

            rgb = cv2.cvtColor(frame, cv2.COLOR_BGR2RGB)
            mp_img = mp.Image(image_format=mp.ImageFormat.SRGB, data=rgb)
            res = landmarker.detect_for_video(mp_img, int(time.monotonic() * 1000))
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
