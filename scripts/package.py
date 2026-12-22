"""Create a portable directory with the matching ASR components, or a clean source zip."""
from pathlib import Path
import hashlib
import shutil
import sys
import tarfile
import zipfile

from components import MODEL, RUNTIME

ROOT = Path(__file__).resolve().parents[1]
DIST = ROOT / 'dist'
NAME = 'Echotide-0.2.0'


def source_files():
    for name in ['Cargo.toml', 'Cargo.lock', 'build.rs', '.gitignore', 'README.md', 'README.zh-CN.md', 'NOTICE.md']:
        yield ROOT / name
    for folder in ['common', 'core', 'voice', 'src', 'ui', 'plugins', 'scripts', 'docs', 'licenses', 'tests']:
        for path in sorted((ROOT / folder).rglob('*')):
            if path.is_file() and (path.name == '.nojekyll' or path.suffix in {
                '.rs', '.toml', '.svg', '.slint', '.rhai', '.py', '.sh', '.md', '.txt', '.png', '.mp4', '.vtt', '.srt', '.html'
            }):
                yield path


def source():
    archive = DIST / (NAME + '-source.zip')
    with zipfile.ZipFile(archive, 'w', zipfile.ZIP_DEFLATED) as z:
        for path in source_files():
            z.write(path, Path('echotide') / path.relative_to(ROOT))
    return archive


def portable(target, build):
    win = target == 'windows-x86_64'
    if not win and target != 'linux-x86_64':
        raise SystemExit('Use scripts/build-macos.sh on macOS')
    name = NAME + '-' + target
    dest = DIST / name
    ext = '.exe' if win else ''
    files = ['echotide' + ext, 'echotide-voice' + ext, RUNTIME[target][0],
             'onnxruntime-LICENSE', 'onnxruntime-ThirdPartyNotices.txt']
    for filename, digest in MODEL.items():
        rel = 'models/zh/' + filename
        if hashlib.sha256((build / rel).read_bytes()).hexdigest() != digest:
            raise ValueError('Unexpected model file ' + rel)
        files.append(rel)
    entries = [(build / path, path) for path in files]
    for p in source_files():
        if p.suffix in {'.txt', '.md', '.png', '.rhai'}:
            entries.append((p, p.relative_to(ROOT)))
    for src, rel in entries:
        path = dest / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(src, path)
    # Only ship whitelisted entries. Ignore any local data in a reused dist folder.
    if win:
        archive = DIST / (name + '.zip')
        with zipfile.ZipFile(archive, 'w', zipfile.ZIP_DEFLATED) as z:
            for _, rel in entries:
                z.write(dest / rel, Path(name) / rel)
    else:
        archive = DIST / (name + '.tar.gz')
        with tarfile.open(archive, 'w:gz', compresslevel=6) as tar:
            for _, rel in entries:
                path = dest / rel
                info = tar.gettarinfo(str(path), arcname=str(Path(name) / rel))
                info.uid = info.gid = 0
                info.uname = info.gname = ''
                info.mode = 0o755 if path.name in ('echotide', 'echotide-voice') else 0o644
                with path.open('rb') as f:
                    tar.addfile(info, f)
    return archive


if __name__ == '__main__':
    DIST.mkdir(exist_ok=True)
    target = sys.argv[1]
    artifact = source() if target == 'source' else portable(
        target, Path(sys.argv[2] if len(sys.argv) > 2 else 'target/release'))
    print(hashlib.sha256(artifact.read_bytes()).hexdigest(), artifact.name, sep='  ')
