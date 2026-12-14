from orphan_cleanup.scanner import scan_path_dirs


def test_scan_does_not_crash_on_missing_dir(monkeypatch):
    monkeypatch.setenv("PATH", "/nonexistent-dir-xyz")
    assert scan_path_dirs() == []
