import tempfile
import unittest
from pathlib import Path
from tasks import PROJECTS, SERVICES, discover, execute
from jobs import Task


class PanelTests(unittest.TestCase):
    def test_discover(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for name, marker in PROJECTS.items():
                path = root / name / marker
                path.parent.mkdir(parents=True, exist_ok=True)
                path.touch()
            self.assertEqual(set(discover(root)), set(PROJECTS))

    def test_empty(self):
        with tempfile.TemporaryDirectory() as tmp:
            self.assertEqual(discover(Path(tmp)), {})

    def test_ports_distinct(self):
        self.assertEqual(len(set(port for _, port in SERVICES.values())), len(SERVICES))

    def test_worker_error(self):
        with tempfile.TemporaryDirectory() as tmp:
            job = Task({"root": tmp, "action": "invalid"})
            try:
                with job.process.stdout as stdout:
                    self.assertTrue(stdout.read())
                self.assertNotEqual(job.process.wait(timeout=10), 0)
            finally:
                job.release()


if __name__ == "__main__":
    unittest.main()
