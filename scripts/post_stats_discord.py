#!/usr/bin/env python3
"""Posts the Typhon survey stats and dashboard link to Discord from GitHub Actions."""
import json
import os
import urllib.request

ENDPOINT = "https://script.google.com/macros/s/AKfycbzdoV7l5T0B23ArwtNDDx17sGr6-yVXnxJOg-0LTCETMFHkxsWbbpbi568IObeb8kbbYg/exec"
CHANNEL_ID = os.environ.get("DISCORD_STATS_CHANNEL_ID", "1579539774316875806")
TOKEN = os.environ["DISCORD_BOT_TOKEN"]


def fetch(url: str) -> str:
    with urllib.request.urlopen(url, timeout=90) as response:
        return response.read().decode('utf-8')


def post(content: str) -> None:
    payload = json.dumps({'content': content, 'allowed_mentions': {'parse': []}}).encode('utf-8')
    request = urllib.request.Request(
        f'https://discord.com/api/v10/channels/{CHANNEL_ID}/messages',
        data=payload,
        headers={
            'Authorization': f'Bot {TOKEN}',
            'Content-Type': 'application/json',
            'User-Agent': 'TyphonStatsBot/1.0 (+https://github.com/Love-or-tire/Typhon-linux-updates)',
        },
        method='POST',
    )
    with urllib.request.urlopen(request, timeout=30) as response:
        print('posted', response.status)


def main() -> None:
    stats = fetch(ENDPOINT + '?cmd=stats')
    dashboard = fetch(ENDPOINT + '?cmd=dashboard')
    for i in range(0, len(stats), 1800):
        post(stats[i:i + 1800])
    post('\U0001F4C8 Bi\u1ec3u \u0111\u1ed3 \u0111\u1ea7y \u0111\u1ee7: ' + dashboard)


if __name__ == '__main__':
    main()