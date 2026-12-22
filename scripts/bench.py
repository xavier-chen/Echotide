"""Time whole short-lived workers and check the same 16 kHz input via WAV and stdin."""
import statistics
import subprocess
import sys
import time
import wave

worker = sys.argv[1]
for filename in sys.argv[2:]:
    with wave.open(filename, 'rb') as f:
        assert (f.getframerate(), f.getsampwidth(), f.getnchannels()) == (16000, 2, 1)
        audio_sec = f.getnframes() / f.getframerate()
        raw = f.readframes(f.getnframes())
    times = []
    for _ in range(5):
        start = time.perf_counter()
        out = subprocess.check_output([worker, filename])
        times.append(time.perf_counter() - start)
    pcm = subprocess.check_output([worker, '--pcm'], input=raw)
    assert pcm == out and out.strip()
    median = statistics.median(times)
    print(filename, out.decode('utf8').strip())
    print(f'Audio {audio_sec:.3f}s, median {median:.3f}s, RTF {median/audio_sec:.3f}, runs (ms)', [round(x * 1000) for x in times])
