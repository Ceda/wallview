import hashlib
import io
import json
import subprocess
import tarfile
import tempfile
import unittest
from pathlib import Path

from source_index import JOBS, digest, validate

IDENTITY = {"version": "2026.1.1.dev1", "profile": "dev-without-radio-firmware",
            "commit": "a" * 40}
WARNING = "WARNING: missing upstream source"
METADATA = dict(package="fixture", license="MIT", source="wallview.tar.zst",
                notices="NOTICES.txt", patches="none", config="test", scripts="test",
                sha256="1" * 64)


def archive(path, image="rootfs.tar", link=None):
    data = io.BytesIO()
    with tarfile.open(fileobj=data, mode="w") as tar:
        for name, value in {"legal-info/README": WARNING, "wallview.commit": "a" * 40,
                            "image.sha256": "1" * 64 + "  " + image}.items():
            info = tarfile.TarInfo(name)
            content = (value + "\n").encode()
            info.size = len(content)
            tar.addfile(info, io.BytesIO(content))
        if link:
            info = tarfile.TarInfo("sub/link")
            info.type, info.linkname = tarfile.SYMTYPE, link
            tar.addfile(info)
    path.write_bytes(subprocess.check_output(["zstd", "-qc"], input=data.getvalue()))


class SourceIndex(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.stage = Path(tmp.name) / "stage"
        self.stage.mkdir()
        self.receipt = self.stage.parent / "reviewed.json"
        self.index = {"identity": IDENTITY, "jobs": {}, "remedies": {}, "objects": {
            name: METADATA for name in ("boot", "initramfs", "rootfs", "chromium", "slot")}}
        version, commit = IDENTITY["version"], IDENTITY["commit"]
        content = {
            "BUILD-INFO.json": json.dumps({"identity": IDENTITY}),
            "rauc-info.json": json.dumps({"version": version, "compatible": "wallview-nspanel-pro-86"}),
            "os-release": f'ID=wallview\nVERSION_ID="{version}"\nWALLVIEW_VARIANT=dev',
            "manifest.raucm": f"[update]\nversion={version}\nbuild={commit}\n"
                              f"[meta.wallview]\nvariant=dev\ncommit={commit}",
        }
        for job, names in JOBS.items():
            files = {}
            self.index["jobs"][job] = {"identity": IDENTITY.copy(), "files": files}
            if job == "bundle":
                names = names | {f"wallview-{version}.raucb"}
            for name in names:
                path = self.stage / name
                if name.endswith(".tar.zst"):
                    archive(path, "rootfs.erofs" if job == "rootfs" else "rootfs.tar")
                else:
                    path.write_text(content.get(name, name))
                if name.endswith("-legal-info.tar.zst"):
                    self.index["remedies"][name] = {
                        WARNING: {"explanation": "provided separately", "file": f"{job}-buildroot.tar.zst"}}
                files[name] = dict(METADATA, bytes=path.stat().st_size, sha256=digest(path),
                                   url=f"https://example.org/{version}/{name}")

    def create(self):
        self.receipt.write_text(json.dumps(self.index))
        self.pin = digest(self.receipt)
        validate(self.stage, self.receipt, self.pin, True)

    def test_round_trip(self):
        self.create()
        validate(self.stage, self.receipt, self.pin)
        for name in ("SHA256SUMS", "SOURCE-INDEX.json", "wallview.tar.zst", "BUILD.md"):
            path = self.stage / name
            original = path.read_bytes()
            path.write_bytes(original + b"x")
            with self.assertRaises(ValueError):
                validate(self.stage, self.receipt, self.pin)
            path.write_bytes(original)
        self.receipt.write_text("{}")
        with self.assertRaisesRegex(ValueError, "unapproved"):
            validate(self.stage, self.receipt, self.pin)

    def test_missing(self):
        jobs = self.index["jobs"]
        for job in list(jobs):
            record = jobs.pop(job)
            with self.assertRaisesRegex(ValueError, "job"):
                self.create()
            jobs[job] = record
        del jobs["bundle"]["files"]["BUILD.md"]
        with self.assertRaisesRegex(ValueError, "required"):
            self.create()

    def test_unlisted_and_linked(self):
        path = self.stage / "extra"
        path.touch()
        with self.assertRaisesRegex(ValueError, "unexpected staging"):
            self.create()
        path.unlink()
        doc = self.stage / "INSTALL.md"
        doc.rename(path)
        doc.symlink_to(path)
        with self.assertRaisesRegex(ValueError, "independent"):
            self.create()

    def test_unsafe_archive(self):
        path = self.stage / "linux.tar.zst"
        archive(path, link="../../outside")
        self.index["jobs"]["boot"]["files"][path.name].update(
            bytes=path.stat().st_size, sha256=digest(path))
        with self.assertRaisesRegex(ValueError, "unsafe link"):
            self.create()

    def test_warning(self):
        self.index["remedies"]["rootfs-legal-info.tar.zst"].clear()
        with self.assertRaisesRegex(ValueError, "warning"):
            self.create()

    def test_mixed_jobs(self):
        self.index["jobs"]["rootfs"]["identity"]["commit"] = "b" * 40
        with self.assertRaisesRegex(ValueError, "wrong build"):
            self.create()

    def test_stale_image(self):
        self.index["objects"]["initramfs"] = dict(METADATA, sha256="2" * 64)
        with self.assertRaisesRegex(ValueError, "Buildroot"):
            self.create()


if __name__ == "__main__":
    unittest.main()
