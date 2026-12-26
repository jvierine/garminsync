import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from garminsync import backup, watches
from garmin_usb import exchange, HEADER


class SyncTest(unittest.TestCase):
    def test_history(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            src = base / "watch"
            first, second = base / "2026-01-01", base / "2026-01-02"
            with self.assertRaises(RuntimeError):
                backup(src, first)
            (src / "GARMIN").mkdir(parents=True)
            marker = Path("GARMIN/GarminDevice.xml")
            (src / marker).write_text("device")
            (src / "activity.fit").write_bytes(b"abc")
            backup(src, first)
            backup(src, second)
            self.assertTrue((first / marker).samefile(second / marker))
            (src / "activity.fit").write_bytes(b"xyz")
            backup(src, second)
            self.assertEqual((first / "activity.fit").read_bytes(), b"abc")
            (src / "activity.fit").unlink()
            backup(src, second)
            self.assertEqual((second / "activity.fit").read_bytes(), b"xyz")

    def test_filter(self):
        with tempfile.TemporaryDirectory() as tmp:
            for i, (vendor, pid) in enumerate([("091e","0003"), ("091e","5150"),
                                               ("1234","5150"), ("091e","abcd")]):
                dev = Path(tmp) / str(i)
                dev.mkdir()
                for key, val in dict(idVendor=vendor, idProduct=pid, busnum="1", devnum=str(i+1)).items():
                    (dev / key).write_text(val)
            self.assertEqual(sorted(watches(Path(tmp))), [(1,1,"0003"), (1,2,"5150")])

    @patch("garmin_usb.time.sleep")
    def test_switch(self, sleep):
        from unittest.mock import Mock
        for locked, protocol, expected in [(0, 1050, True), (1, 1050, False), (0, 10, False)]:
            device, out, bulk, irq = Mock(), Mock(), Mock(), Mock()
            for ep, attr, addr in [(out,2,3), (bulk,2,129), (irq,3,130)]:
                ep.bmAttributes, ep.bEndpointAddress = attr, addr
            device.get_active_configuration.return_value = {(0,0): [out, bulk, irq]}
            irq.read.side_effect = [HEADER.pack(0,6,0), HEADER.pack(0,2,0), HEADER.pack(0,2,0)]
            bulk.read.side_effect = [HEADER.pack(20,8843,1)+bytes([locked]), b"",
                                     HEADER.pack(20,253,3)+b"A"+protocol.to_bytes(2,"little")]
            if expected:
                exchange(device)
            else:
                with self.assertRaises(RuntimeError):
                    exchange(device)
            ids = [HEADER.unpack_from(call.args[0])[1] for call in out.write.call_args_list]
            self.assertEqual(1071 in ids, expected)
            if expected:
                self.assertEqual(ids, [5,8843,254,1071])
