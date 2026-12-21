import io
import os
import tarfile
import tempfile
import unittest
from unittest import mock

from viberdb import fetch


def _tar(members, mode):
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode=mode) as t:
        for name, data, link in members:
            info = tarfile.TarInfo(name)
            if link:
                info.type, info.linkname = tarfile.SYMTYPE, link
                t.addfile(info)
            else:
                info.size = len(data)
                t.addfile(info, io.BytesIO(data))
    return buf.getvalue()


def _ar(members):
    out = b'!<arch>\n'
    for name, data in members:
        out += f'{name + "/":16}{0:<12}{0:<6}{0:<6}{100644:<8}{len(data):<10}`\n'.encode() + data
        if len(data) & 1:
            out += b'\n'
    return out


def fake_deb(path):
    control = _tar([('./control', b'Package: viber\nVersion: 29.7.0.15\n', None)], 'w:gz')
    data = _tar([('./opt/viber/lib/libQt6Core.so.6', b'core', None),
                 ('./opt/viber/lib/libQt6Sql.so.6', b'sql', None),
                 ('./opt/viber/lib/libQt6Sql.so', b'', '/opt/viber/lib/libQt6Sql.so.6'),
                 ('./opt/viber/lib/libQt6Gui.so.6', b'gui', None),
                 ('./opt/viber/plugins/sqldrivers/libqsqlite.so', b'driver', None),
                 ('./opt/viber/Viber', b'app', None)], 'w:xz')
    with open(path, 'wb') as f:
        f.write(_ar([('debian-binary', b'2.0\n'), ('control.tar.gz', control), ('data.tar.xz', data)]))


class FetchTest(unittest.TestCase):
    def test_version_and_extract_only_needed_files(self):
        with tempfile.TemporaryDirectory() as d:
            deb = os.path.join(d, 'viber.deb')
            fake_deb(deb)
            self.assertEqual(fetch._version(deb), '29.7.0.15')
            out = os.path.join(d, 'out')
            with mock.patch.object(fetch, '_check_deps'):
                fetch._extract(deb, out)
            files = sorted(os.path.relpath(os.path.join(r, f), out) for r, _, fs in os.walk(out) for f in fs)
            self.assertEqual(files, ['lib/libQt6Core.so.6', 'lib/libQt6Sql.so', 'lib/libQt6Sql.so.6',
                                     'plugins/sqldrivers/libqsqlite.so'])
            self.assertEqual(os.readlink(os.path.join(out, 'lib/libQt6Sql.so')), 'libQt6Sql.so.6')

    def test_installed_viber_comes_first(self):
        with tempfile.TemporaryDirectory() as d:
            got, installed = os.path.join(d, 'got'), os.path.join(d, 'installed')
            for v in (got, installed):
                os.makedirs(os.path.join(v, 'plugins', 'sqldrivers'))
                open(os.path.join(v, fetch.DRIVER), 'w').close()
            with mock.patch.object(fetch, 'CURRENT', got), mock.patch.object(fetch, 'INSTALLED', os.path.join(d, 'none')):
                self.assertEqual(fetch.default_viber_dir(), os.path.realpath(got))
            with mock.patch.object(fetch, 'CURRENT', got), mock.patch.object(fetch, 'INSTALLED', installed):
                self.assertEqual(fetch.default_viber_dir(), installed)


if __name__ == '__main__':
    unittest.main()
