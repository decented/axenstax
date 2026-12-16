"""Claim site tests (2026-12 security review, D19).

    cd tools/sites/claim && .venv/bin/python -m pytest -q
"""

import logging
import os
import stat
import sys
from unittest.mock import patch

import pytest

sys.path.insert(0, os.path.dirname(__file__))


@pytest.fixture()
def site(tmp_path, monkeypatch):
    monkeypatch.setenv("CLAIM_DATA_DIR", str(tmp_path))
    monkeypatch.setenv("PRINTFUL_TOKEN", "test-token")
    for m in ("app", "codes", "printful"):
        sys.modules.pop(m, None)
    import app as appmod
    import printful
    from starlette.testclient import TestClient

    variant = printful.Variant(sync_variant_id=7, product_id=1, product_name="Tee",
                               name="Tee", size="M", color="Black", price="20")
    monkeypatch.setattr(appmod, "get_variants", lambda: [variant])
    appmod._guesses.clear()
    return appmod, TestClient(appmod.app)


def _order(code, **over):
    form = {"code": code, "sync_variant_id": "7", "name": "Jane Doe", "address1": "1 High St",
            "city": "Leeds", "country_code": "GB", "zip": "LS1 1AA", "email": "jane@example.org"}
    form.update(over)
    return form


def test_eleven_bad_codes_in_a_minute_get_429(site):
    appmod, client = site
    statuses = [client.post("/claim", data=_order(f"BADCODE{i}")).status_code for i in range(11)]
    assert statuses[:10] == [400] * 10
    assert statuses[10] == 429
    # The status check on the page counts too, and is refused while limited.
    assert client.get("/?code=ANOTHER1").status_code == 429


def test_the_page_status_check_is_limited_too(site):
    appmod, client = site
    for i in range(appmod.GUESS_MAX):
        assert client.get(f"/?code=WRONG{i:03d}").status_code == 200
    assert client.get("/?code=WRONG999").status_code == 429
    assert client.get("/").status_code == 200, "the bare page is never limited"


def test_an_ipv6_client_counts_by_its_64(site):
    appmod, _ = site

    class R:
        def __init__(self, host):
            self.client = type("C", (), {"host": host})()

    assert appmod._client_key(R("2001:db8:1:2::5")) == appmod._client_key(R("2001:db8:1:2::ffff"))
    assert appmod._client_key(R("2001:db8:1:2::5")) != appmod._client_key(R("2001:db8:1:3::5"))
    assert appmod._client_key(R("203.0.113.7")) == "203.0.113.7"


def test_a_good_code_still_works_and_is_not_counted(site):
    appmod, client = site
    import codes
    code = codes.generate(1)[0]

    class Ok:
        ok = True
        status_code = 200

        def json(self):
            return {"result": {"id": 42, "status": "draft"}}

    with patch("printful.requests.request", return_value=Ok()):
        r = client.post("/claim", data=_order(code))
    assert r.status_code == 200
    assert not appmod._guesses


def test_printful_error_text_is_never_logged(site, caplog):
    appmod, client = site
    import codes
    code = codes.generate(1)[0]

    class Bad:
        ok = False
        status_code = 400
        text = '{"error": {"reason": "BadRequest", "message": "Recipient Jane Doe at 1 High St is invalid"}}'

        def json(self):
            return {"code": 400, "result": "Recipient Jane Doe at 1 High St is invalid",
                    "error": {"reason": "BadRequest",
                              "message": "Recipient Jane Doe at 1 High St is invalid"}}

    caplog.set_level(logging.DEBUG)
    with patch("printful.requests.request", return_value=Bad()):
        r = client.post("/claim", data=_order(code))
    assert r.status_code == 502
    logged = "\n".join(rec.getMessage() for rec in caplog.records)
    assert "Printful 400 BadRequest" in logged
    assert "Jane Doe" not in logged and "High St" not in logged
    assert codes.status(code) == "valid", "the code is given back"


def test_codes_file_is_private(site, tmp_path):
    import codes
    codes.generate(2)
    mode = stat.S_IMODE((tmp_path / "codes.json").stat().st_mode)
    assert mode & 0o077 == 0, oct(mode)
