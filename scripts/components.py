"""Build-time only. Fetch pinned model files and extract the native runtime without Python bindings."""
import hashlib
import io
import os
import platform
import sys
import urllib.request
import zipfile
from pathlib import Path

RUNTIME = {
    'linux-x86_64': ('libonnxruntime.so', '8bace4e0d46480fbeeb7bbe1ffe1f080e6663a42d1086ff95c1551f2d39e7872'),
    'windows-x86_64': ('onnxruntime.dll', '1f9cc0a55349c584f083c1c076e611a7c35d5b867d5d6e6d6c823bf821978088'),
    'darwin-arm64': ('libonnxruntime.dylib', '2ff531ad8496281b4297f32b83b01cdd719617e2351ffe0dba5684fb283afa1f'),
    'darwin-x86_64': ('libonnxruntime.dylib', '162f4ca894ec3de1a6fd53589e511e06ecdc3ff646849b62a9da7489dee9ce95'),
}
WHEELS = {
    'darwin-arm64': '3d/41/fba0cabccecefe4a1b5fc8020c44febb334637f133acefc7ec492029dd2c/onnxruntime-1.23.2-cp313-cp313-macosx_13_0_arm64.whl',
    'darwin-x86_64': 'fe/f9/2d49ca491c6a986acce9f1d1d5fc2099108958cc1710c28e89a032c9cfe9/onnxruntime-1.23.2-cp313-cp313-macosx_13_0_x86_64.whl',
    'linux-x86_64': 'f2/2b/b57c8a2466a3126dbe0a792f56ad7290949b02f47b86216cd47d857e4b77/onnxruntime-1.23.2-cp313-cp313-manylinux_2_27_x86_64.manylinux_2_28_x86_64.whl',
    'windows-x86_64': '4a/93/aba75358133b3a941d736816dd392f687e7eab77215a6e429879080b76b6/onnxruntime-1.23.2-cp313-cp313-win_amd64.whl',
}
MODEL = {
    'model.int8.onnx': '68c9c943840f7d9cf3e8a4970ba50f404feb5277f611fa82b7e72267786fa84a',
    'tokens.txt': '6fed8c6c248516f38e7faa19404b57413e8ce259f1cbc1fa4aebc86eac32fdfd',
}
BASE = 'https://huggingface.co/csukuangfj/sherpa-onnx-streaming-zipformer-small-ctc-zh-int8-2025-04-01/resolve/'
REV = '763e4e5169ede1a08c65ee03b20ee6adb797ad0a'

def fetch(url, digest):
    cache = Path(os.environ.get('ECHOTIDE_CACHE', 'target/assets')) / digest
    cache.parent.mkdir(parents=True, exist_ok=True)
    if cache.exists():
        data = cache.read_bytes()
    else:
        print('Downloading', url, flush=True)
        with urllib.request.urlopen(url, timeout=60) as f:
            data = f.read(50_000_000)
    if hashlib.sha256(data).hexdigest() != digest:
        raise RuntimeError('SHA256 mismatch: ' + url)
    if not cache.exists():
        cache.write_bytes(data)
    return data

def install(out, target):
    name, sha = RUNTIME[target]
    out.mkdir(parents=True, exist_ok=True)
    url = 'https://files.pythonhosted.org/packages/' + WHEELS[target]
    with zipfile.ZipFile(io.BytesIO(fetch(url, sha))) as z:
        for file in ['LICENSE', 'ThirdPartyNotices.txt']:
            (out / ('onnxruntime-' + file)).write_bytes(z.read('onnxruntime/' + file))
        native = next(x for x in z.namelist() if x.startswith(('onnxruntime/capi/libonnxruntime.so.', 'onnxruntime/capi/libonnxruntime.', 'onnxruntime/capi/onnxruntime.dll')))
        lib = out / name
        if lib.is_symlink():
            lib.unlink()
        lib.write_bytes(z.read(native))
    dest = out / 'models' / 'zh'
    dest.mkdir(parents=True, exist_ok=True)
    for file, digest in MODEL.items():
        path = dest / file
        if path.is_symlink():
            path.unlink()
        path.write_bytes(fetch(BASE + REV + '/' + file, digest))
    print('Ready:', out)

if __name__ == '__main__':
    arch = platform.machine().lower().replace('amd64', 'x86_64')
    default = platform.system().lower() + '-' + arch
    install(Path(sys.argv[1] if len(sys.argv)>1 else 'target/release'), sys.argv[2] if len(sys.argv)>2 else default)
