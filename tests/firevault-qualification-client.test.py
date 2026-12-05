import hashlib
import importlib.util
import io
import json
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location('qualification', Path(__file__).parents[1] / 'tools/firevault-qualification.py')
client = importlib.util.module_from_spec(spec)
spec.loader.exec_module(client)

class Reply(io.BytesIO):
    status = 206
    def __init__(self, body, headers=None):
        super().__init__(body)
        self.headers = headers or {}

class OriginTests(unittest.TestCase):
    def test_explicit_https_origins_keep_tls_boundary(self):
        self.assertEqual(client.validate_origin('https://worker.example.test:9443/'), 'https://worker.example.test:9443')
        for origin in [None, 'http://worker.test', 'https://user:secret@worker.test', 'https://worker.test/path', 'https://worker.test?q=x', 'https://worker.test#x', 'https://worker.test:bad']:
            with self.assertRaises(RuntimeError):
                client.validate_origin(origin)

class DownloadTests(unittest.TestCase):
    def exercise(self, root, allowed=True, prefix=b'abcd'):
        data=b'abcdefgh'
        digest=hashlib.sha256(data).hexdigest()
        target=Path(root)/'model.bin'
        part=Path(str(target)+'.part')
        part.write_bytes(prefix)
        ranges=[]
        def get(route, headers=None):
            if route == '/qualification':
                return Reply(json.dumps({'transcriptionReference':{'modelSha256':digest,'modelBytes':8}}).encode())
            if route == '/transfer-state':
                return Reply(json.dumps({'allowed':allowed,'reason':'router missing','maxBytesPerSecond':262144}).encode())
            ranges.append(headers['Range'])
            return Reply(data[4:],{'Content-Range':'bytes 4-7/8','ETag':'"'+digest+'"'})
        args=SimpleNamespace(resource='model',output=str(target))
        with patch.object(client.time,'sleep'), patch.object(client.shutil,'disk_usage',return_value=SimpleNamespace(free=10**12)):
            client.download(args,get)
        return target,part,ranges

    def test_resume_checks_complete_digest_before_installing(self):
        with tempfile.TemporaryDirectory() as root:
            target,part,ranges=self.exercise(root)
            self.assertEqual(target.read_bytes(),b'abcdefgh')
            self.assertFalse(part.exists())
            self.assertEqual(ranges,['bytes=4-7'])

    def test_network_hold_retains_partial_without_installing(self):
        with tempfile.TemporaryDirectory() as root:
            with self.assertRaisesRegex(RuntimeError,'Transfer held'):
                self.exercise(root,allowed=False)
            self.assertEqual((Path(root)/'model.bin.part').read_bytes(),b'abcd')
            self.assertFalse((Path(root)/'model.bin').exists())

    def test_wrong_partial_never_becomes_approved_model(self):
        with tempfile.TemporaryDirectory() as root:
            with self.assertRaisesRegex(RuntimeError,'Checksum mismatch'):
                self.exercise(root,prefix=b'xxxx')
            self.assertFalse((Path(root)/'model.bin').exists())
            self.assertTrue((Path(root)/'model.bin.part').exists())

if __name__ == '__main__':
    unittest.main()
