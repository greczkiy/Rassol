"""Read-only local audit for the proposed RASSOL portable Windows layout.

--write-lists creates two new text files with relative source names and package names only.
The source root and build outputs are never modified. No package is extracted or run.
"""
import argparse
import collections
import hashlib
import json
import os
from pathlib import Path
import re
import stat
import zipfile

HERE = Path(__file__).resolve().parent
BASE = HERE.parent
EXES = {'Rassol.exe', 'engine/RassolCore.exe'}
DOCS = {'INSTALL.md','MODS.md','PATCH-HISTORY.md','README.md', 'CHANGELOG.md', 'LICENSE', 'rassol-portable.txt',
        'licenses/D3D12MA-LICENSE.txt', 'licenses/D3D12MA-NOTICES.txt',
        'licenses/VI-Ultrawide-CREDITS.txt', 'licenses/Archivo-OFL.txt',
        'licenses/Opus-COPYING.txt', 'licenses/libdeflate-COPYING.txt'}
EXTRA_DOCS = {'CREDITS.md', 'SOURCE.md', 'THIRD-PARTY-NOTICES.md', 'licenses/THIRD-PARTY-NOTICES.md'}
IGNORE = {'target', 'dist', 'node_modules', '.git', '.pnpm-store', '.cache', 'gen'}
SHADER = re.compile(r'[a-f0-9]{16}\.(?:pixel|vertex|mesh|compute)')
OD = '191ecaed66eea3b1.compute.dxil'
PATHS = ('C:\\Users\\', 'C:/Users/', 'OneDrive\\', '\\GPU-Research\\', '/GPU-Research/')
ID = re.compile(rb'(?:VODKA|RASSOL)-BUILD-ID:([a-zA-Z0-9._:-]{1,140});')
SOURCE_ASSETS = {
    'launcher/src/fonts/archivo-italic-latin.woff2',
    'launcher/src/fonts/archivo-latin.woff2',
    'launcher/src-tauri/icons/icon.ico', 'launcher/src-tauri/icons/icon.png',
    'crates/larp-formats/src/bcpack/bcpack-tables.bin',
}


def linked(path):
    item = path.lstat()
    return stat.S_ISLNK(item.st_mode) or bool(getattr(item, 'st_file_attributes', 0) & 0x400)


def inventory(root, src=False):
    if linked(root):
        raise ValueError('Refusing linked root')
    def error(_):
        raise ValueError('Unreadable directory')
    for base, dirs, files in os.walk(root, onerror=error):
        if src:
            dirs[:] = [d for d in dirs if d not in IGNORE]
        for name in dirs + files:
            p = Path(base) / name
            if linked(p):
                raise ValueError('Linked entry found')
            if name in files and (not p.is_file() or (not src and p.stat().st_nlink > 1)):
                raise ValueError('Invalid or hard-linked file')
            yield p.relative_to(root).as_posix(), name in dirs


def source_kind(name):
    p = Path(name)
    if name.startswith('.github/') or name == 'scripts/publish-mirror.ps1':
        return 'exclude-upstream'
    if name.startswith('third-party/'):
        return 'existing-source-dependency'
    if name in SOURCE_ASSETS:
        return 'required-build-asset'
    if name in {'README.md', 'CHANGELOG.md', '.gitignore', 'scripts/build-release.ps1',
                'scripts/vodka-setup.nsi', 'scripts/get-runtimes.ps1'}:
        return 'adapt-for-release'
    if name.startswith(('linux/', 'scripts/', 'docs/', 'shaders/disabled/')):
        return 'review-support'
    if p.suffix.lower() not in {'.rs', '.toml', '.lock', '.cpp', '.h', '.c', '.txt', '.md',
                                '.ts', '.json', '.yaml', '.mjs', '.css', '.svg', '.html',
                                '.hlsl', '.hlsli', '.views', '.interface', '.cbvs', '.srvs', '.tsrvs', '.tuavs'} and name not in {
                                    '.larp-root', 'LICENSE', 'launcher/.gitignore', 'crates/larp-ultrawide/LICENSE'}:
        return 'inspect'
    return 'source-review'


def shader_map(src):
    rust = (src / 'crates/larp-gpu/src/retired_shaders.rs').read_text('utf-8')
    match = re.findall(r'const\s+RETIRED:\s*&\[&str\]\s*=\s*&\[(.*?)\];', re.sub('//.*', '', rust), re.S)
    if len(match) != 1:
        raise ValueError('Expected exactly one RETIRED list')
    retired = {k.strip().strip('"') for k in match[0].strip().rstrip(',').split(',')}
    if not all(SHADER.fullmatch(k) for k in retired):
        raise ValueError('Invalid RETIRED list')
    package = {}
    for p in (src / 'shaders/replace').iterdir():
        if p.suffix not in {'.hlsl', '.views', '.interface', '.cbvs', '.srvs', '.tsrvs', '.tuavs'}:
            continue
        if not SHADER.fullmatch(p.stem) or linked(p):
            raise ValueError('Invalid shader file')
        if p.stem in retired:
            continue
        name = p.with_suffix('.dxil').name if p.suffix == '.hlsl' else p.name
        package['shader-replace/' + name] = p
    if 'shader-replace/' + OD not in package:
        raise ValueError('Blackwell shader missing')
    package['shader-replace/nvidia-od/' + OD] = package['shader-replace/' + OD]
    return package


def source_audit(src, write):
    names = {path: source_kind(path) for path, isdir in inventory(src, True) if not isdir}
    key_files = {'.cargo/config.toml', '.larp-root', 'LICENSE', 'Cargo.toml', 'Cargo.lock', 'rust-toolchain.toml',
                 'apps/larp/build.rs', 'apps/larp/build_support/shader_output.rs', 'apps/larp/Cargo.toml',
                 'launcher/package.json', 'launcher/index.html', 'launcher/pnpm-lock.yaml',
                 'launcher/pnpm-workspace.yaml', 'launcher/tsconfig.json', 'launcher/public/coast.svg',
                 'launcher/src/main.ts', 'launcher/src/fonts/OFL.txt', 'launcher/src-tauri/build.rs',
                 'launcher/src-tauri/capabilities/main.json', 'launcher/src-tauri/Cargo.toml',
                 'launcher/src-tauri/Cargo.lock', 'launcher/src-tauri/tauri.conf.json',
                 'launcher/src-tauri/src/main.rs', 'launcher/src-tauri/src/platform/mod.rs',
                 'crates/larp-gpu/src/retired_shaders.rs', 'crates/larp-gpu/d3d12ma/LICENSE.txt',
                 'crates/larp-gpu/d3d12ma/NOTICES.txt', 'crates/larp-ultrawide/CREDITS.txt',
                 'third-party/opus-1.5.2/COPYING', 'third-party/libdeflate-1.27/COPYING'} | SOURCE_ASSETS
    missing = key_files - set(names)
    if missing:
        raise ValueError('Missing source paths ' + ', '.join(sorted(missing)))
    shaders = shader_map(src)
    if len(shaders) != 182 or sum(n.endswith('.dxil') for n in shaders) != 96:
        raise ValueError('GPU-016 shader list changed, review before packaging')
    pub = sorted(EXES | DOCS | shaders.keys())
    if write:
        if src.resolve() in HERE.parents or src.resolve() == HERE:
            raise ValueError('Write lists outside the source tree only')
        if any((HERE / fn).exists() for fn in ('source-map.tsv', 'portable.txt')):
            raise ValueError('Existing lists are preserved')
        with (HERE / 'source-map.tsv').open('x', encoding='utf-8', newline='\n') as f:
            f.write('classification\trelative_path\n')
            for n in sorted(names):
                f.write(names[n] + '\t' + n + '\n')
        with (HERE / 'portable.txt').open('x', encoding='utf-8', newline='\n') as f:
            f.write('\n'.join(pub) + '\n')
    def source(name):
        return (src / 'launcher' / name).read_text('utf-8')
    platform = source('src-tauri/src/platform/mod.rs')
    commands = source('src-tauri/src/main.rs')
    ui = source('src/main.ts')
    update_guards = all((
        'const UPDATES: bool = false;' in platform, 'update_mode: "manual"' in platform,
        'if platform::UPDATES' in commands, commands.count('platform::authorize_update()?;') >= 3,
        "updateMode !== 'manual'" in ui))
    summary = dict(sourceFiles=len(names), sourceKinds=collections.Counter(names.values()),
                   updateGuardPatterns=update_guards, requiredPackageFiles=len(pub),
                   shaderTypes=collections.Counter(Path(n).suffix for n in shaders))
    return summary, shaders, set(pub)


def check_package(path, required, shaders):
    errors, warnings = [], []
    members, seen = {}, set()
    hashes, ids = {}, {}
    archive = None
    if linked(path):
        raise ValueError('Linked package')
    if path.is_file():
        archive = zipfile.ZipFile(path, 'r')
    try:
        if archive:
            entries = []
            for item in archive.infolist():
                attrs = item.external_attr >> 16
                if (stat.S_ISLNK(attrs) or (item.external_attr & 0x400) or
                        (item.flag_bits & 1) or item.orig_filename != item.filename):
                    raise ValueError('Linked, ambiguous or encrypted archive member')
                entries.append((item.filename.removesuffix('/'), item.is_dir(), item))
        else:
            entries = [(n, d, path / n) for n, d in inventory(path)]
        if len(entries) > 1024:
            raise ValueError('Too many entries for this layout')
        prefixes = {n.split('/')[0] for n, _, _ in entries}
        prefix = next(iter(prefixes)) if archive and len(prefixes) == 1 else ''
        expected_dirs = {'engine','engine/mods','engine/mods/our-radio','engine/mods/our-radio/music','shader-replace', 'shader-replace/nvidia-od', 'licenses'}
        for n, is_dir, obj in entries:
            if ('\\' in n or ':' in n or any(not part or part in {'.', '..'} or
                    part.endswith((' ', '.')) for part in n.split('/'))):
                raise ValueError('Invalid relative path')
            if n.casefold() in seen:
                raise ValueError('Duplicate name')
            seen.add(n.casefold())
            if prefix:
                if n == prefix and is_dir:
                    continue
                n = n.removeprefix(prefix + '/')
            if is_dir:
                if n not in expected_dirs:
                    errors.append('Unexpected directory')
            else:
                members[n] = obj
        extras = members.keys() - required - EXTRA_DOCS
        if extras:
            errors.append('Unexpected file count ' + str(len(extras)))
        missing = sorted(required - members.keys())
        if missing:
            errors.append('Required files missing')
        for n in sorted((required | EXTRA_DOCS) & members.keys()):
            obj = members[n]
            length = obj.file_size if archive else obj.stat().st_size
            limit = (100 if n in EXES else 16 if n.endswith('.dxil') else 2) * 1024 * 1024
            if not (0 < length <= limit):
                errors.append('Empty or oversize ' + n)
                continue
            with (archive.open(obj) if archive else obj.open('rb')) as f:
                data = f.read(limit + 1)
            if len(data) != length:
                raise ValueError('Length mismatch')
            digest = hashlib.sha256(data).hexdigest()
            if n in EXES:
                hashes[n] = digest
                stamps = set(ID.findall(data))
                if not data.startswith(b'MZ') or len(stamps) != 1 or b'dev' in stamps:
                    errors.append('Invalid executable or build ID ' + n)
                else:
                    ids[n] = next(iter(stamps)).decode('ascii')
                if b'api.github.com/repos/skuza-oss/vodka' in data:
                    warnings.append('Upstream release endpoint present ' + n)
                if b'skuza-oss/vodka/issues/new' in data:
                    warnings.append('Issue link still points to upstream ' + n)
            elif n in shaders:
                if n.endswith('.dxil'):
                    if not data.startswith(b'DXBC') or b'DXIL' not in data:
                        errors.append('Unexpected shader container ' + n)
                    if n.endswith(OD):
                        hashes[n] = digest
                elif data != shaders[n].read_bytes():
                    errors.append('Shader metadata differs from source ' + n)
            elif n == 'rassol-portable.txt' and length > 128:
                errors.append('Unexpected marker content length')
            if any(s.encode(enc) in data for s in PATHS for enc in ('utf-8', 'utf-16le')):
                errors.append('Local path marker in ' + n)
            if re.search(rb'ghp_[A-Za-z0-9]{25,}|github_pat_[A-Za-z0-9_]{24,}|BEGIN (?:OPENSSH |RSA |EC )?PRIVATE KEY',data):
                errors.append('Credential-like marker in ' + n)
        if archive and not any(
                n == ((prefix + "/") if prefix else "") + "engine/mods/our-radio/music"
                and is_dir for n, is_dir, _ in entries):
            errors.append("Missing empty Our Radio music folder")
        if not archive and not (path/"engine/mods/our-radio/music").is_dir():
            errors.append("Missing empty Our Radio music folder")
        if len(ids) == 2 and len(set(ids.values())) != 1:
            errors.append('Executables use different build IDs')
        if 'shader-replace/' + OD in hashes and hashes['shader-replace/' + OD] == hashes.get('shader-replace/nvidia-od/' + OD):
            errors.append('Blackwell shader is identical to optimized variant')
        return dict(files=len(members), missing=missing, errors=errors, warnings=warnings,
                    identifiers=ids, sha256=hashes, passedLayoutChecks=not errors)
    finally:
        if archive:
            archive.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--source', type=Path, default=BASE)
    parser.add_argument('--package', type=Path, help='closed ZIP or clean staging directory, never a game folder')
    parser.add_argument('--write-lists', action='store_true', help='create new metadata lists beside this file')
    args = parser.parse_args()
    summary, shaders, required = source_audit(args.source, args.write_lists)
    good = summary['updateGuardPatterns']
    if args.package:
        layout = summary['package'] = check_package(args.package, required, shaders)
        good = good and layout['passedLayoutChecks']
    print(json.dumps(summary, indent=2))
    return 0 if good else 1


if __name__ == '__main__':
    try:
        raise SystemExit(main())
    except (ValueError, OSError, zipfile.BadZipFile, RuntimeError) as err:
        raise SystemExit(str(err) if isinstance(err, ValueError) else type(err).__name__)
