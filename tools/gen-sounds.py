#!/usr/bin/env python3
"""Regenerate Ignis's mono PCM notification cues."""
import math
from pathlib import Path
import struct
import wave

RATE = 48000
DEST = Path(__file__).resolve().parents[1] / "crates/phoenix-desktop/assets/sounds"
# MIDI pitches. Related actions share a pair of notes in reverse order.
CUES = {
    "mute": (64, 60), "unmute": (60, 64),
    "deafen": (60, 55), "undeafen": (55, 60),
    "user_join": (60, 67), "user_leave": (67, 60), "user_moved": (64, 67, 64),
    "camera_on": (64, 69), "camera_off": (69, 64),
    "ptt_start": (67,), "ptt_stop": (60,),
    "disconnect": (67, 64, 55), "reconnect": (55, 64, 67),
    "stream_started": (60, 64, 69), "stream_ended": (69, 64, 60),
    "stream_user_joined": (62, 69), "stream_user_left": (69, 62),
    "activity_launch": (64, 67, 72), "activity_end": (72, 67, 64),
    "activity_user_join": (67, 72), "activity_user_left": (72, 67),
    "call_calling": (55, 62), "call_ringing": (64, 67, 72, 67),
    "message1": (67, 76), "message2": (67, 74), "message3": (72,),
    "mention1": (64, 72, 76), "ddr-left": (60,), "ddr-down": (64,),
    "ddr-up": (67,), "ddr-right": (72,), "ember_loop": (48, 55, 60, 64),
}


def generate(name, pitches):
    step = 0.24 if name.startswith("call_") else 0.11
    duration = step + 0.18
    end = step * (len(pitches) - 1) + duration
    pause = 1.0 if name == "call_ringing" else 0.04
    samples = [0.0] * round((end + pause) * RATE)
    for index, pitch in enumerate(pitches):
        frequency = 440 * 2 ** ((pitch - 69) / 12)
        start = round(step * index * RATE)
        for i in range(round(duration * RATE)):
            t = i / RATE
            envelope = min(t / 0.015, 1) * (0.55 + 0.45 * math.exp(-18 * t))
            envelope *= min(1, (duration - t) / 0.15) ** 2
            phase = math.tau * frequency * t
            tone = math.sin(phase) + 0.12 * math.sin(2 * phase) + 0.035 * math.sin(3 * phase)
            samples[start + i] += 8500 * envelope * tone
    with wave.open(str(DEST / f"{name}.wav"), "wb") as out:
        out.setparams((1, 2, RATE, 0, "NONE", "not compressed"))
        out.writeframes(b"".join(struct.pack("<h", round(s)) for s in samples))


if __name__ == "__main__":
    DEST.mkdir(parents=True, exist_ok=True)
    for cue, notes in CUES.items():
        generate(cue, notes)
