#!/usr/bin/env python3
"""Upload a file to Cloudflare R2 with S3 multipart, then check its size.

Credentials come from a private env file (default ~/.config/typhon/r2-upload.env) with
R2_ENDPOINT, R2_ACCESS_KEY_ID, R2_SECRET_ACCESS_KEY and R2_BUCKET; nothing secret lives here.

    typhon-r2-upload.py FILE [KEY]
"""
import os
import pathlib
import sys

import boto3
from botocore.config import Config
from boto3.s3.transfer import TransferConfig


def load_env(path):
    env = {}
    for line in pathlib.Path(path).read_text().splitlines():
        if "=" in line and not line.lstrip().startswith("#"):
            k, v = line.split("=", 1)
            env[k.strip()] = v.strip()
    return env


def main():
    src = pathlib.Path(sys.argv[1])
    key = sys.argv[2] if len(sys.argv) > 2 else src.name
    env = load_env(os.environ.get("R2_ENV", pathlib.Path.home() / ".config/typhon/r2-upload.env"))
    s3 = boto3.client("s3", endpoint_url=env["R2_ENDPOINT"], region_name="auto",
                      aws_access_key_id=env["R2_ACCESS_KEY_ID"],
                      aws_secret_access_key=env["R2_SECRET_ACCESS_KEY"],
                      config=Config(retries={"max_attempts": 10, "mode": "adaptive"},
                                    connect_timeout=30, read_timeout=300))
    total = src.stat().st_size
    done = [0, -1]

    def progress(n):
        done[0] += n
        pct = done[0] * 100 // total
        if pct != done[1] and pct % 5 == 0:
            done[1] = pct
            print(f"{pct}% ({done[0] / 2**30:.2f} GiB)", flush=True)

    cfg = TransferConfig(multipart_threshold=64 * 2**20, multipart_chunksize=64 * 2**20, max_concurrency=4)
    s3.upload_file(str(src), env["R2_BUCKET"], key, Config=cfg, Callback=progress,
                   ExtraArgs={"ContentType": "application/octet-stream"})
    head = s3.head_object(Bucket=env["R2_BUCKET"], Key=key)
    ok = head["ContentLength"] == total
    print(f"uploaded {key}: {head['ContentLength']} bytes, {'OK' if ok else 'SIZE MISMATCH'}", flush=True)
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
