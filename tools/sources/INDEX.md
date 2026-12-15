# Check a Dev source directory

Use Python 3.11 or later and zstd on an isolated host. Keep a flat staging directory with one writer. Use a separate, reviewed JSON receipt and its SHA-256 from the approver. A digest computed from the current staging directory cannot establish what was approved. All receipt fields will be public. Include only reviewed distribution metadata.

```sh
python3 tools/sources/source_index.py create "$STAGE" "$RECEIPT" "$APPROVED_SHA256"
python3 tools/sources/source_index.py check "$STAGE" "$RECEIPT" "$APPROVED_SHA256"
python3 tools/sources/test_source_index.py
```

Create adds a canonical copy of the receipt as `SOURCE-INDEX.json` and writes `SHA256SUMS` over the index and all delivered files. Check compares both byte for byte and validates the whole directory again. Discard partial staging on failure.

## Receipt fields

- `identity` contains `version` (Dev version), `commit` (40 lowercase hex digits) and `profile` (`dev-without-radio-firmware`). Use the same identity in `BUILD-INFO.json` and each job. Include the run and attempt there for a CI build.
- `jobs` maps each name in `JOBS` in source_index.py to an object containing `identity` and `files`. Each files map uses basenames as keys. Include the required names and the signed `wallview-<version>.raucb` in the bundle job. List any additional parts explicitly.
- `objects` maps generated object names to metadata. Include at least the boot image, initramfs base tar, pre-Chromium rootfs, Chromium tree and completed slot under `boot`, `initramfs`, `rootfs`, `chromium` and `slot`. Retain intermediate binaries separately.
- Each file and object has `sha256`, `package`, `license`, `source` and `notices` (both refer to delivered filenames), and descriptions or paths for `patches`, `config` and `scripts`. State when none apply. Files also have `bytes` and a durable HTTPS `url`.
- `remedies` has one map per legal-info archive, keyed by its filename. For every distinct Buildroot `WARNING:` line in `legal-info/README`, use the entire line as the key. Give an `explanation` and the delivered `file` supplying the remedy. Use an empty map for a clean report. Archive the collector record contents at the tar root, including `wallview.commit` and `image.sha256`.

The fixture in test_source_index.py constructs a minimal receipt. Reviewers still need to reconcile package contents, nested source archives, warning remedies, actual jobs and intermediate digests, test the URLs and rebuild, and verify signatures and extracted images. This local check does not publish anything.
